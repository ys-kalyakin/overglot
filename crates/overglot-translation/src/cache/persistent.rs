//! Bounded single-file key-value store for cached translations.
//!
//! Entries live in a `redb` database keyed by the cache-key fingerprint.
//! Every commit is durable and atomic, so a store is opened instead of
//! replayed, updates happen in place, and an unusable file is recreated
//! instead of repaired.

use std::{
    collections::HashMap,
    fs::{self, File},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

use redb::{
    Database, DatabaseError, ReadableTable, ReadableTableMetadata, StorageError, TableDefinition,
};
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

use crate::cache::CacheKey;

const STORE_VERSION: u32 = 1;
const TABLE: TableDefinition<&[u8], &[u8]> = TableDefinition::new("translations");
/// Recency timestamp kept in front of every encoded record value so a
/// startup scan can order entries without decoding their bodies.
const RECENCY_BYTES: usize = 8;

/// Hot-layer capacity used by the application.
pub const DEFAULT_HOT_CAPACITY: usize = 1_024;
/// Default maximum number of entries retained in the persistent store.
pub const DEFAULT_MAX_ENTRIES: usize = 20_000;

/// Limits and hot-layer capacity for a persistent translation cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PersistentCacheConfig {
    pub hot_capacity: usize,
    pub max_entries: usize,
}

impl Default for PersistentCacheConfig {
    fn default() -> Self {
        Self {
            hot_capacity: DEFAULT_HOT_CAPACITY,
            max_entries: DEFAULT_MAX_ENTRIES,
        }
    }
}

impl PersistentCacheConfig {
    pub(crate) fn normalized(self) -> Self {
        Self {
            hot_capacity: self.hot_capacity.max(1),
            max_entries: self.max_entries.max(1),
        }
    }
}

/// The body stored under a fingerprint. The recency timestamp travels in the
/// value prefix, not here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct StoredRecord {
    v: u32,
    key: CacheKey,
    translation: String,
}

impl StoredRecord {
    fn new(key: CacheKey, translation: String) -> Self {
        Self {
            v: STORE_VERSION,
            key,
            translation,
        }
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let record: Self = serde_json::from_slice(bytes).ok()?;
        (record.v == STORE_VERSION).then_some(record)
    }
}

/// Splits an encoded value into its recency prefix and record body.
fn decode_value(bytes: &[u8]) -> Option<(u64, StoredRecord)> {
    let (prefix, body) = bytes.split_at_checked(RECENCY_BYTES)?;
    let last_used_ms = u64::from_be_bytes(prefix.try_into().ok()?);
    Some((last_used_ms, StoredRecord::decode(body)?))
}

fn encode_value(last_used_ms: u64, record: &StoredRecord) -> Vec<u8> {
    let mut value = Vec::with_capacity(RECENCY_BYTES + 64);
    value.extend_from_slice(&last_used_ms.to_be_bytes());
    // Encoding a record of plain strings cannot fail; fall back to an empty
    // value that decode rejects rather than panicking.
    serde_json::to_writer(&mut value, record).ok();
    value
}

/// One line of the legacy append-only journal left by previous versions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct LegacyRecord {
    v: u32,
    key: CacheKey,
    translation: String,
    last_used_ms: u64,
}

impl LegacyRecord {
    fn decode(bytes: &[u8]) -> Option<Self> {
        let record: Self = serde_json::from_slice(bytes).ok()?;
        (record.v == STORE_VERSION).then_some(record)
    }
}

/// Best-effort persistent store. When the file cannot be used, `inner` is
/// `None` and the caller continues with the hot layer only.
pub(crate) struct PersistentStore {
    inner: Option<StoreInner>,
    error: Option<String>,
}

impl PersistentStore {
    pub(crate) fn open(path: PathBuf, config: PersistentCacheConfig) -> Self {
        match StoreInner::open(path, config) {
            Ok(inner) => Self {
                inner: Some(inner),
                error: None,
            },
            Err(error) => {
                tracing::warn!(
                    %error,
                    "translation cache persistence is unavailable; using memory only"
                );
                Self {
                    inner: None,
                    error: Some(error),
                }
            }
        }
    }

    pub(crate) fn lookup(&mut self, key: &CacheKey, now_ms: u64) -> Option<String> {
        self.inner.as_mut()?.lookup(key, now_ms)
    }

    /// Stores an entry and reports the fingerprints pruned by this write, if
    /// the store went over its limit.
    pub(crate) fn store(
        &mut self,
        key: &CacheKey,
        translation: &str,
        now_ms: u64,
    ) -> (bool, Vec<[u8; 32]>) {
        match &mut self.inner {
            Some(inner) => inner.store(key, translation, now_ms),
            None => (false, Vec::new()),
        }
    }

    /// Hands every live entry to `visit` once. Used by the cache to rebuild
    /// its similarity index at open.
    pub(crate) fn for_each_entry(&self, visit: &mut impl FnMut(&CacheKey)) {
        if let Some(inner) = &self.inner {
            inner.for_each_entry(visit);
        }
    }

    pub(crate) fn clear(&mut self) {
        if let Some(inner) = &mut self.inner {
            inner.clear();
        }
    }

    pub(crate) fn flush(&mut self) {
        // Every committed transaction is already durable; nothing is buffered.
    }

    pub(crate) fn len(&self) -> usize {
        self.inner.as_ref().map_or(0, |inner| inner.recency.len())
    }

    pub(crate) fn bytes(&self) -> u64 {
        self.inner.as_ref().map_or(0, |inner| inner.stored_bytes())
    }

    pub(crate) fn error(&self) -> Option<&str> {
        self.error
            .as_deref()
            .or_else(|| self.inner.as_ref().and_then(|inner| inner.error.as_deref()))
    }
}

struct StoreInner {
    path: PathBuf,
    config: PersistentCacheConfig,
    db: Database,
    /// Fingerprint to recency timestamp, mirroring the stored values so
    /// eviction order is known without touching the database.
    recency: HashMap<[u8; 32], u64>,
    error: Option<String>,
}

impl StoreInner {
    fn open(path: PathBuf, config: PersistentCacheConfig) -> Result<Self, String> {
        let config = config.normalized();
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            create_cache_dir(parent).map_err(|error| {
                format!(
                    "could not create the translation cache directory {}: {error}",
                    parent.display()
                )
            })?;
        }

        let (db, created_fresh) = open_database(&path)?;
        set_owner_only(&path);
        ensure_table(&db)?;

        let mut store = Self {
            path,
            config,
            db,
            recency: HashMap::new(),
            error: None,
        };

        if created_fresh
            && let Some(legacy) = legacy_journal_path(&store.path)
            && legacy.exists()
        {
            store.migrate(&legacy);
        }

        store.load_recency();
        let _ = store.prune_if_needed();
        Ok(store)
    }

    fn lookup(&mut self, key: &CacheKey, now_ms: u64) -> Option<String> {
        let fingerprint = key.fingerprint();
        let (last_used, record) = {
            let read_txn = self.db.begin_read().ok()?;
            let table = read_txn.open_table(TABLE).ok()?;
            let guard = table.get(fingerprint.as_slice()).ok()??;
            decode_value(guard.value())?
        };
        if &record.key != key {
            return None;
        }
        if now_ms > last_used
            && let Err(error) = self.write_value(&fingerprint, key, &record.translation, now_ms)
        {
            self.note_error(format!(
                "could not refresh a translation cache entry: {error}"
            ));
        }
        self.recency.insert(fingerprint, now_ms);
        Some(record.translation)
    }

    fn store(&mut self, key: &CacheKey, translation: &str, now_ms: u64) -> (bool, Vec<[u8; 32]>) {
        let fingerprint = key.fingerprint();
        if let Err(error) = self.write_value(&fingerprint, key, translation, now_ms) {
            self.note_error(format!("could not write to the translation cache: {error}"));
            return (false, Vec::new());
        }
        self.recency.insert(fingerprint, now_ms);
        let evicted = self.prune_if_needed();
        (true, evicted)
    }

    fn write_value(
        &self,
        fingerprint: &[u8; 32],
        key: &CacheKey,
        translation: &str,
        now_ms: u64,
    ) -> Result<(), String> {
        let record = StoredRecord::new(key.clone(), translation.to_owned());
        let value = encode_value(now_ms, &record);
        let transaction = self.db.begin_write().map_err(|error| error.to_string())?;
        {
            let mut table = transaction
                .open_table(TABLE)
                .map_err(|error| error.to_string())?;
            table
                .insert(fingerprint.as_slice(), value.as_slice())
                .map_err(|error| error.to_string())?;
        }
        transaction.commit().map_err(|error| error.to_string())
    }

    fn clear(&mut self) {
        if let Err(error) = self.remove_all() {
            self.note_error(format!("could not clear the translation cache: {error}"));
            return;
        }
        self.recency.clear();
    }

    fn remove_all(&self) -> Result<(), String> {
        let transaction = self.db.begin_write().map_err(|error| error.to_string())?;
        {
            let mut table = transaction
                .open_table(TABLE)
                .map_err(|error| error.to_string())?;
            let keys: Vec<Vec<u8>> = table
                .iter()
                .map_err(|error| error.to_string())?
                .filter_map(|item| item.ok())
                .map(|(key, _)| key.value().to_vec())
                .collect();
            for key in keys {
                table
                    .remove(key.as_slice())
                    .map_err(|error| error.to_string())?;
            }
        }
        transaction.commit().map_err(|error| error.to_string())
    }

    /// Evicts the least recently used entries over the limit and returns
    /// their fingerprints. On a write failure the eviction is aborted so the
    /// in-memory recency map stays consistent with the store, and no victims
    /// are reported.
    fn prune_if_needed(&mut self) -> Vec<[u8; 32]> {
        if self.recency.len() <= self.config.max_entries {
            return Vec::new();
        }
        let mut entries: Vec<([u8; 32], u64)> = self
            .recency
            .iter()
            .map(|(&key, &value)| (key, value))
            .collect();
        entries.sort_by(|left, right| left.1.cmp(&right.1).then_with(|| left.0.cmp(&right.0)));
        let excess = self.recency.len() - self.config.max_entries;
        let victims: Vec<[u8; 32]> = entries
            .into_iter()
            .take(excess)
            .map(|(key, _)| key)
            .collect();

        if let Err(error) = self.remove_entries(&victims) {
            self.note_error(format!("could not prune the translation cache: {error}"));
            return Vec::new();
        }
        for fingerprint in &victims {
            self.recency.remove(fingerprint);
        }
        victims
    }

    fn remove_entries(&self, victims: &[[u8; 32]]) -> Result<(), String> {
        let transaction = self.db.begin_write().map_err(|error| error.to_string())?;
        {
            let mut table = transaction
                .open_table(TABLE)
                .map_err(|error| error.to_string())?;
            for fingerprint in victims {
                table
                    .remove(fingerprint.as_slice())
                    .map_err(|error| error.to_string())?;
            }
        }
        transaction.commit().map_err(|error| error.to_string())
    }

    /// Imports a legacy append-only journal into the fresh store. The newest
    /// line per key wins, the entry limit is honored, and the journal is
    /// removed only after a successful commit.
    fn migrate(&mut self, legacy: &Path) {
        let Some(records) = read_journal(legacy, self.config.max_entries) else {
            tracing::warn!(
                path = %legacy.display(),
                "could not read the legacy translation cache journal; starting empty"
            );
            return;
        };
        let transaction = match self.db.begin_write() {
            Ok(transaction) => transaction,
            Err(error) => {
                self.note_error(format!(
                    "could not import the legacy translation cache journal: {error}"
                ));
                return;
            }
        };
        let result = (|| -> Result<(), String> {
            {
                let mut table = transaction
                    .open_table(TABLE)
                    .map_err(|error| error.to_string())?;
                for (fingerprint, record) in &records {
                    let stored = StoredRecord {
                        v: STORE_VERSION,
                        key: record.key.clone(),
                        translation: record.translation.clone(),
                    };
                    let value = encode_value(record.last_used_ms, &stored);
                    table
                        .insert(fingerprint.as_slice(), value.as_slice())
                        .map_err(|error| error.to_string())?;
                }
            }
            transaction.commit().map_err(|error| error.to_string())
        })();

        match result {
            Ok(()) => {
                if let Err(error) = fs::remove_file(legacy) {
                    tracing::warn!(
                        %error,
                        path = %legacy.display(),
                        "imported the legacy translation cache journal but could not remove it"
                    );
                } else {
                    tracing::info!(
                        entries = records.len(),
                        "imported the legacy translation cache journal"
                    );
                }
            }
            Err(error) => {
                self.note_error(format!(
                    "could not import the legacy translation cache journal: {error}"
                ));
            }
        }
    }

    /// Loads the fingerprint-to-recency map from the stored value prefixes.
    fn load_recency(&mut self) {
        let read_txn = match self.db.begin_read() {
            Ok(read_txn) => read_txn,
            Err(error) => {
                self.note_error(format!("could not read the translation cache: {error}"));
                return;
            }
        };
        let table = match read_txn.open_table(TABLE) {
            Ok(table) => table,
            Err(error) => {
                self.note_error(format!("could not read the translation cache: {error}"));
                return;
            }
        };
        let Ok(iter) = table.iter() else {
            self.note_error("could not scan the translation cache".to_owned());
            return;
        };
        for item in iter {
            let Ok((key, value)) = item else { continue };
            let bytes = key.value();
            if bytes.len() != 32 {
                continue;
            }
            let mut fingerprint = [0u8; 32];
            fingerprint.copy_from_slice(bytes);
            let last_used = value
                .value()
                .first_chunk::<RECENCY_BYTES>()
                .map(|prefix| u64::from_be_bytes(*prefix))
                .unwrap_or(0);
            self.recency.insert(fingerprint, last_used);
        }
    }

    /// The size of the live records as reported by the store, which shrinks
    /// when entries are removed even though the file itself does not.
    fn stored_bytes(&self) -> u64 {
        let Ok(read_txn) = self.db.begin_read() else {
            return 0;
        };
        let Ok(table) = read_txn.open_table(TABLE) else {
            return 0;
        };
        table.stats().map(|stats| stats.stored_bytes()).unwrap_or(0)
    }

    /// Hands every live, decodable entry to `visit`. Read errors and undecodable
    /// records are skipped: the rebuild is best-effort.
    fn for_each_entry(&self, visit: &mut impl FnMut(&CacheKey)) {
        let Ok(read_txn) = self.db.begin_read() else {
            return;
        };
        let Ok(table) = read_txn.open_table(TABLE) else {
            return;
        };
        let Ok(iter) = table.iter() else {
            return;
        };
        for item in iter.flatten() {
            if let Some((_, record)) = decode_value(item.1.value()) {
                visit(&record.key);
            }
        }
    }

    fn note_error(&mut self, message: String) {
        tracing::warn!(%message, "translation cache persistence problem");
        self.error = Some(message);
    }
}

/// Opens the store file, recreating it when its contents are unusable.
/// Returns the database and whether the file did not exist before, in which
/// case a legacy journal may need importing.
fn open_database(path: &Path) -> Result<(Database, bool), String> {
    let existed = path.exists();
    match Database::create(path) {
        Ok(db) => Ok((db, !existed)),
        Err(error) if is_unusable_contents(&error) => recreate(path, &error.to_string()),
        Err(DatabaseError::DatabaseAlreadyOpen) => Err(format!(
            "the translation cache {} is locked by another instance",
            path.display()
        )),
        Err(error) => Err(format!("could not open {}: {error}", path.display())),
    }
}

/// Whether an open failure means the file's contents are unusable — a corrupt
/// store, unparseable data, or an older database format. Unwritable or locked
/// locations must not destroy the file.
fn is_unusable_contents(error: &DatabaseError) -> bool {
    match error {
        DatabaseError::Storage(StorageError::Corrupted(_)) => true,
        DatabaseError::Storage(StorageError::Io(io_error)) => {
            io_error.kind() == std::io::ErrorKind::InvalidData
        }
        DatabaseError::UpgradeRequired(_) => true,
        _ => false,
    }
}

/// Moves an unusable store file aside and starts a fresh one.
fn recreate(path: &Path, reason: &str) -> Result<(Database, bool), String> {
    let aside = corrupt_path(path);
    let _ = fs::remove_file(&aside);
    if let Err(error) = fs::rename(path, &aside) {
        return Err(format!(
            "could not move the unusable translation cache aside: {error}"
        ));
    }
    match Database::create(path) {
        Ok(db) => {
            tracing::warn!(
                %reason,
                aside = %aside.display(),
                "the translation cache was unusable and has been recreated"
            );
            Ok((db, true))
        }
        Err(error) => Err(format!("could not recreate {}: {error}", path.display())),
    }
}

fn ensure_table(db: &Database) -> Result<(), String> {
    let transaction = db.begin_write().map_err(|error| error.to_string())?;
    {
        transaction
            .open_table(TABLE)
            .map_err(|error| error.to_string())?;
    }
    transaction.commit().map_err(|error| error.to_string())
}

/// Reads a legacy journal, stopping at the first unusable line. Later lines
/// replace earlier ones; the surviving records are capped at `max_entries`
/// by recency.
fn read_journal(legacy: &Path, max_entries: usize) -> Option<Vec<([u8; 32], LegacyRecord)>> {
    let file = File::open(legacy).ok()?;
    let mut reader = BufReader::new(file);
    let mut latest: HashMap<[u8; 32], LegacyRecord> = HashMap::new();
    let mut line = Vec::new();

    loop {
        line.clear();
        let read = reader.read_until(b'\n', &mut line).ok()?;
        if read == 0 {
            break;
        }
        let body = strip_newline(&line);
        let Some(record) = LegacyRecord::decode(body) else {
            break;
        };
        latest.insert(record.key.fingerprint(), record);
    }

    let mut records: Vec<([u8; 32], LegacyRecord)> = latest.into_iter().collect();
    records.sort_by(|left, right| {
        right
            .1
            .last_used_ms
            .cmp(&left.1.last_used_ms)
            .then_with(|| left.0.cmp(&right.0))
    });
    records.truncate(max_entries);
    Some(records)
}

fn strip_newline(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\n").unwrap_or(line)
}

/// The legacy journal location next to the store, or `None` when the store
/// file itself already uses the legacy name and must not migrate itself.
fn legacy_journal_path(path: &Path) -> Option<PathBuf> {
    let legacy = path.with_extension("jsonl");
    (legacy != path).then_some(legacy)
}

fn corrupt_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_else(|| "translations.redb".into());
    name.push(".corrupt");
    path.with_file_name(name)
}

fn create_cache_dir(path: &Path) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    builder.mode(0o700);
    builder.create(path)
}

/// Best-effort owner-only permissions on the store file.
fn set_owner_only(path: &Path) {
    #[cfg(unix)]
    if let Ok(metadata) = fs::symlink_metadata(path) {
        let mut permissions = metadata.permissions();
        permissions.set_mode(0o600);
        let _ = fs::set_permissions(path, permissions);
    }
}

#[cfg(test)]
mod tests {
    use overglot_core::EngineKind;

    use overglot_core::Language;

    use super::*;

    fn key(text: &str) -> CacheKey {
        CacheKey {
            normalized_text: text.into(),
            provider: "deepseek".into(),
            model: "deepseek-flash".into(),
            source_language: Language::Ja,
            target_language: "ru".into(),
            prompt_fingerprint: "abc".into(),
            prompt_options: "3:20".into(),
            game_notes: String::new(),
            prompt_identity: 0,
            engine: EngineKind::OpenAi,
        }
    }

    #[test]
    fn stored_value_round_trips_through_the_prefix() {
        let record = StoredRecord::new(key("こんにちは"), "Привет".into());
        let encoded = encode_value(42, &record);
        let (last_used, decoded) = decode_value(&encoded).expect("value decodes");
        assert_eq!(last_used, 42);
        assert_eq!(decoded, record);
    }

    #[test]
    fn an_unknown_record_version_is_rejected() {
        let record = StoredRecord::new(key("こんにちは"), "Привет".into());
        let mut value = serde_json::to_value(&record).expect("record serializes");
        value["v"] = 999.into();
        let mut encoded = 42u64.to_be_bytes().to_vec();
        encoded.extend_from_slice(serde_json::to_vec(&value).unwrap().as_slice());
        assert!(decode_value(&encoded).is_none());
    }

    #[test]
    fn a_truncated_value_is_rejected() {
        let record = StoredRecord::new(key("こんにちは"), "Привет".into());
        let encoded = encode_value(42, &record);
        assert!(decode_value(&encoded[..RECENCY_BYTES]).is_none());
        assert!(decode_value(&encoded[..encoded.len() - 1]).is_none());
    }

    #[test]
    fn legacy_journal_records_decode() {
        let json = format!(
            r#"{{"v":1,"key":{},"translation":"Привет","last_used_ms":42}}"#,
            serde_json::to_string(&key("こんにちは")).unwrap()
        );
        let record = LegacyRecord::decode(json.as_bytes()).expect("legacy record decodes");
        assert_eq!(record.translation, "Привет");
        assert_eq!(record.last_used_ms, 42);

        let mut unknown = json.replace(r#""v":1"#, r#""v":7"#);
        assert!(LegacyRecord::decode(unknown.as_bytes()).is_none());
        unknown.clear();
        assert!(LegacyRecord::decode(unknown.as_bytes()).is_none());
    }

    #[test]
    fn the_legacy_journal_sits_next_to_the_store() {
        let path = Path::new("/tmp/overglot/translations.redb");
        assert_eq!(
            legacy_journal_path(path).as_deref(),
            Some(Path::new("/tmp/overglot/translations.jsonl"))
        );
        assert_eq!(
            corrupt_path(path),
            Path::new("/tmp/overglot/translations.redb.corrupt")
        );
    }

    #[test]
    fn a_store_named_like_the_journal_has_no_legacy_path() {
        let path = Path::new("/tmp/overglot/translations.jsonl");
        assert_eq!(legacy_journal_path(path), None);
    }
}
