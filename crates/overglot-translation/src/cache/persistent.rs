//! Bounded on-disk journal for cached translations.

use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};

use crate::cache::CacheKey;

const JOURNAL_VERSION: u32 = 1;

/// Hot-layer capacity used by the application.
pub const DEFAULT_HOT_CAPACITY: usize = 1_024;
/// Default maximum number of entries retained in the persistent store.
pub const DEFAULT_MAX_ENTRIES: usize = 20_000;
/// Default maximum size of the persistent journal.
pub const DEFAULT_MAX_BYTES: u64 = 32 * 1024 * 1024;

/// Limits and hot-layer capacity for a persistent translation cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PersistentCacheConfig {
    pub hot_capacity: usize,
    pub max_entries: usize,
    pub max_bytes: u64,
}

impl Default for PersistentCacheConfig {
    fn default() -> Self {
        Self {
            hot_capacity: DEFAULT_HOT_CAPACITY,
            max_entries: DEFAULT_MAX_ENTRIES,
            max_bytes: DEFAULT_MAX_BYTES,
        }
    }
}

impl PersistentCacheConfig {
    pub(crate) fn normalized(self) -> Self {
        Self {
            hot_capacity: self.hot_capacity.max(1),
            max_entries: self.max_entries.max(1),
            max_bytes: self.max_bytes.max(1),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct JournalRecord {
    v: u32,
    key: CacheKey,
    translation: String,
    last_used_ms: u64,
}

impl JournalRecord {
    fn new(key: CacheKey, translation: String, last_used_ms: u64) -> Self {
        Self {
            v: JOURNAL_VERSION,
            key,
            translation,
            last_used_ms,
        }
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let record: Self = serde_json::from_slice(bytes).ok()?;
        (record.v == JOURNAL_VERSION).then_some(record)
    }
}

#[derive(Clone, Copy, Debug)]
struct RecordRef {
    offset: u64,
    len: u32,
    last_used_ms: u64,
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

    pub(crate) fn store(&mut self, key: &CacheKey, translation: &str, now_ms: u64) -> bool {
        self.inner
            .as_mut()
            .is_some_and(|inner| inner.store(key, translation, now_ms))
    }

    pub(crate) fn clear(&mut self) {
        if let Some(inner) = &mut self.inner {
            inner.clear();
        }
    }

    pub(crate) fn flush(&mut self) {
        if let Some(inner) = &mut self.inner {
            inner.flush();
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.inner.as_ref().map_or(0, |inner| inner.index.len())
    }

    pub(crate) fn bytes(&self) -> u64 {
        self.inner.as_ref().map_or(0, |inner| inner.bytes)
    }

    pub(crate) fn error(&self) -> Option<&str> {
        self.error
            .as_deref()
            .or_else(|| self.inner.as_ref().and_then(|inner| inner.error.as_deref()))
    }
}

impl Drop for PersistentStore {
    fn drop(&mut self) {
        if let Some(inner) = &mut self.inner
            && let Err(error) = inner.writer.sync_data()
        {
            tracing::warn!(%error, "could not flush the translation cache on drop");
        }
    }
}

struct StoreInner {
    path: PathBuf,
    config: PersistentCacheConfig,
    reader: File,
    writer: File,
    index: HashMap<[u8; 32], RecordRef>,
    bytes: u64,
    read_only: bool,
    needs_rewrite: bool,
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

        let writer = open_append(&path)
            .map_err(|error| format!("could not open {}: {error}", path.display()))?;
        let reader_file = File::open(&path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        let mut reader = BufReader::new(reader_file);
        let (index, valid_bytes, corrupt_at) = replay(&mut reader)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        let reader = reader.into_inner();

        let mut store = Self {
            path,
            config,
            reader,
            writer,
            index,
            bytes: valid_bytes,
            read_only: false,
            needs_rewrite: false,
            error: None,
        };

        if let Some(offset) = corrupt_at {
            match store.writer.set_len(offset) {
                Ok(()) => {
                    store.bytes = offset;
                    tracing::warn!(
                        offset,
                        "discarded an unusable tail of the translation cache"
                    );
                }
                Err(error) => {
                    store.read_only = true;
                    store.note_error(format!(
                        "could not truncate the unusable translation cache tail: {error}"
                    ));
                }
            }
        }

        store.prune_if_needed();
        Ok(store)
    }

    fn lookup(&mut self, key: &CacheKey, now_ms: u64) -> Option<String> {
        let fingerprint = key.fingerprint();
        let record_ref = *self.index.get(&fingerprint)?;
        let mut buffer = vec![0u8; record_ref.len as usize];
        self.reader.seek(SeekFrom::Start(record_ref.offset)).ok()?;
        self.reader.read_exact(&mut buffer).ok()?;
        let body = buffer.strip_suffix(b"\n").unwrap_or(&buffer);
        let record = JournalRecord::decode(body)?;
        if &record.key != key {
            return None;
        }
        if let Some(entry) = self.index.get_mut(&fingerprint) {
            entry.last_used_ms = now_ms;
        }
        Some(record.translation)
    }

    fn store(&mut self, key: &CacheKey, translation: &str, now_ms: u64) -> bool {
        if self.read_only {
            return false;
        }
        if self.needs_rewrite
            && let Err(error) = self.compact()
        {
            self.note_error(format!("could not rewrite the translation cache: {error}"));
            return false;
        }

        let record = JournalRecord::new(key.clone(), translation.to_owned(), now_ms);
        let mut line = match serde_json::to_vec(&record) {
            Ok(line) => line,
            Err(error) => {
                self.note_error(format!(
                    "could not encode a translation cache record: {error}"
                ));
                return false;
            }
        };
        line.push(b'\n');

        let offset = self.bytes;
        let len = line.len() as u64;
        if let Err(error) = self.writer.write_all(&line) {
            if self.writer.set_len(offset).is_err() {
                self.read_only = true;
            }
            self.note_error(format!(
                "could not append to the translation cache: {error}"
            ));
            return false;
        }
        self.bytes = offset + len;
        self.index.insert(
            key.fingerprint(),
            RecordRef {
                offset,
                len: len as u32,
                last_used_ms: now_ms,
            },
        );
        self.prune_if_needed();
        true
    }

    fn clear(&mut self) {
        self.index.clear();
        self.bytes = 0;
        if let Err(error) = self.writer.set_len(0) {
            self.needs_rewrite = true;
            self.note_error(format!("could not truncate the translation cache: {error}"));
        } else {
            self.needs_rewrite = false;
        }
    }

    fn flush(&mut self) {
        if let Err(error) = self.writer.sync_data() {
            self.note_error(format!("could not flush the translation cache: {error}"));
        }
    }

    fn prune_if_needed(&mut self) {
        if self.index.len() <= self.config.max_entries && self.bytes <= self.config.max_bytes {
            return;
        }
        if let Err(error) = self.compact() {
            self.note_error(format!("could not compact the translation cache: {error}"));
        }
    }

    fn compact(&mut self) -> io::Result<()> {
        let mut records = Vec::with_capacity(self.index.len());
        for (&fingerprint, &record_ref) in &self.index {
            let mut buffer = vec![0u8; record_ref.len as usize];
            self.reader.seek(SeekFrom::Start(record_ref.offset))?;
            self.reader.read_exact(&mut buffer)?;
            let body = buffer.strip_suffix(b"\n").unwrap_or(&buffer);
            let Some(record) = JournalRecord::decode(body) else {
                continue;
            };
            if record.key.fingerprint() != fingerprint {
                continue;
            }
            records.push((record, record_ref.last_used_ms));
        }
        records.sort_by(|left, right| {
            right
                .1
                .cmp(&left.1)
                .then_with(|| left.0.key.fingerprint().cmp(&right.0.key.fingerprint()))
        });

        let entry_limit = (self.config.max_entries.saturating_mul(9) / 10).max(1);
        let byte_limit = (self.config.max_bytes.saturating_mul(9) / 10).max(1);
        let mut selected = Vec::new();
        let mut selected_bytes = 0u64;
        for (mut record, last_used_ms) in records {
            if selected.len() >= entry_limit {
                break;
            }
            record.last_used_ms = last_used_ms;
            let line_len = serde_json::to_vec(&record).map_err(json_error)?.len() as u64 + 1;
            if selected_bytes.saturating_add(line_len) > byte_limit {
                continue;
            }
            selected_bytes += line_len;
            selected.push((record, line_len));
        }

        let temporary = temporary_path(&self.path);
        let result = (|| -> io::Result<()> {
            let mut temporary_file = open_truncated(&temporary)?;
            let mut index = HashMap::with_capacity(selected.len());
            let mut offset = 0u64;
            for (record, line_len) in &selected {
                let line = serde_json::to_vec(record).map_err(json_error)?;
                temporary_file.write_all(&line)?;
                temporary_file.write_all(b"\n")?;
                index.insert(
                    record.key.fingerprint(),
                    RecordRef {
                        offset,
                        len: *line_len as u32,
                        last_used_ms: record.last_used_ms,
                    },
                );
                offset += *line_len;
            }
            temporary_file.sync_all()?;
            drop(temporary_file);
            fs::rename(&temporary, &self.path)?;

            self.reader = File::open(&self.path)?;
            self.writer = open_append(&self.path)?;
            self.index = index;
            self.bytes = offset;
            self.needs_rewrite = false;
            Ok(())
        })();

        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result
    }

    fn note_error(&mut self, message: String) {
        tracing::warn!(%message, "translation cache persistence problem");
        self.error = Some(message);
    }
}

type Replay = (HashMap<[u8; 32], RecordRef>, u64, Option<u64>);

fn replay(reader: &mut BufReader<File>) -> io::Result<Replay> {
    let mut index = HashMap::new();
    let mut offset = 0u64;
    let mut line = Vec::new();
    let mut corrupt_at = None;

    loop {
        line.clear();
        let start = offset;
        let read = reader.read_until(b'\n', &mut line)?;
        if read == 0 {
            break;
        }
        offset += read as u64;
        if !line.ends_with(b"\n") {
            corrupt_at = Some(start);
            break;
        }
        let body = &line[..line.len() - 1];
        if body.is_empty() {
            continue;
        }
        let Some(record) = JournalRecord::decode(body) else {
            corrupt_at = Some(start);
            break;
        };
        index.insert(
            record.key.fingerprint(),
            RecordRef {
                offset: start,
                len: u32::try_from(read).unwrap_or(u32::MAX),
                last_used_ms: record.last_used_ms,
            },
        );
    }

    Ok((index, offset, corrupt_at))
}

fn json_error(error: serde_json::Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

fn temporary_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_else(|| "translations.jsonl".into());
    name.push(".tmp");
    path.with_file_name(name)
}

fn create_cache_dir(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    builder.mode(0o700);
    builder.create(path)
}

fn open_append(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).read(true).append(true);
    #[cfg(unix)]
    options.mode(0o600);
    options.open(path)
}

fn open_truncated(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    options.mode(0o600);
    options.open(path)
}

#[cfg(test)]
mod tests {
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
        }
    }

    #[test]
    fn journal_record_round_trip() {
        let record = JournalRecord::new(key("こんにちは"), "Привет".into(), 42);
        let encoded = serde_json::to_vec(&record).expect("record serializes");
        let decoded = JournalRecord::decode(&encoded).expect("record deserializes");
        assert_eq!(decoded, record);
    }

    #[test]
    fn journal_rejects_an_unknown_version() {
        let record = JournalRecord::new(key("こんにちは"), "Привет".into(), 42);
        let mut value = serde_json::to_value(&record).expect("record serializes");
        value["v"] = 999.into();
        let encoded = serde_json::to_vec(&value).expect("record serializes");
        assert!(JournalRecord::decode(&encoded).is_none());
    }
}
