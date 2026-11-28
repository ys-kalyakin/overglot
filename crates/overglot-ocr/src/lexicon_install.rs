//! First-start installation of the English Hunspell dictionary.
//!
//! The pinned upstream release archive is downloaded, verified against the
//! recorded size and SHA-256, and unpacked into the local data directory
//! with the same verify-then-rename flow as the OCR models. When the
//! archive is unreachable or fails verification, nothing is installed and
//! OCR fails open until a later start retries.

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::models::{Downloader, HttpDownloader, ModelError, download_verified, file_has_digest};

/// The pinned lexicon archive facts recorded in `data/lexicon.toml`.
pub const BUNDLED_LEXICON_MANIFEST: &str = include_str!("../data/lexicon.toml");

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct LexiconManifest {
    /// The upstream dictionary archive release asset.
    pub artifact_url: String,
    /// The affix-rule file inside the archive, installed next to the archive.
    pub artifact_aff: String,
    /// The dictionary file inside the archive, installed next to the archive.
    pub artifact_dic: String,
    /// Expected byte size of the archive.
    pub size: u64,
    /// Expected lowercase hex SHA-256 of the archive.
    pub sha256: String,
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum LexiconInstallError {
    #[error("lexicon manifest is invalid: {0}")]
    Manifest(String),
    #[error("lexicon download failed: {0}")]
    Download(String),
    #[error("no network connection while downloading the lexicon")]
    Offline,
    #[error("lexicon size mismatch for {file}: expected {expected}, got {actual}")]
    SizeMismatch {
        file: String,
        expected: u64,
        actual: u64,
    },
    #[error("lexicon checksum mismatch for {file}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        file: String,
        expected: String,
        actual: String,
    },
    #[error("lexicon archive is unusable: {0}")]
    Archive(String),
    #[error("lexicon installation failed: {0}")]
    Io(String),
}

impl LexiconManifest {
    pub fn bundled() -> Result<Self, LexiconInstallError> {
        Self::from_toml_str(BUNDLED_LEXICON_MANIFEST)
    }

    pub fn from_toml_str(input: &str) -> Result<Self, LexiconInstallError> {
        let value: toml::Value = toml::from_str(input)
            .map_err(|error| LexiconInstallError::Manifest(error.to_string()))?;
        let lexicon = value
            .get("lexicon")
            .ok_or_else(|| LexiconInstallError::Manifest("missing [lexicon] table".to_owned()))?;
        let artifact_url = lexicon
            .get("artifact_url")
            .and_then(toml::Value::as_str)
            .ok_or_else(|| {
                LexiconInstallError::Manifest("missing string `artifact_url`".to_owned())
            })?
            .to_owned();
        if !artifact_url.starts_with("https://") && !artifact_url.starts_with("http://") {
            return Err(LexiconInstallError::Manifest(
                "`artifact_url` must be an http(s) URL".to_owned(),
            ));
        }
        let artifact_aff = entry_name(lexicon, "artifact_aff")?;
        let artifact_dic = entry_name(lexicon, "artifact_dic")?;
        let size = lexicon
            .get("size")
            .and_then(toml::Value::as_integer)
            .ok_or_else(|| LexiconInstallError::Manifest("missing integer `size`".to_owned()))?;
        if size <= 0 {
            return Err(LexiconInstallError::Manifest(
                "`size` must be positive".to_owned(),
            ));
        }
        let sha256 = lexicon
            .get("sha256")
            .and_then(toml::Value::as_str)
            .ok_or_else(|| LexiconInstallError::Manifest("missing string `sha256`".to_owned()))?
            .to_owned();
        if !is_lowercase_hex(&sha256) {
            return Err(LexiconInstallError::Manifest(
                "`sha256` must be 64 lowercase hex characters".to_owned(),
            ));
        }
        Ok(Self {
            artifact_url,
            artifact_aff,
            artifact_dic,
            size: size as u64,
            sha256,
        })
    }

    /// The archive file name under the lexicon root, taken from the URL.
    pub fn archive_file(&self) -> Option<&str> {
        self.artifact_url
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty())
    }
}

/// Reads and validates an archive entry name from the manifest: present,
/// non-empty, and a bare file name.
fn entry_name(lexicon: &toml::Value, key: &str) -> Result<String, LexiconInstallError> {
    let name = lexicon
        .get(key)
        .and_then(toml::Value::as_str)
        .ok_or_else(|| LexiconInstallError::Manifest(format!("missing string `{key}`")))?
        .to_owned();
    if name.is_empty() || name.contains('/') || name.contains('\\') || name == ".." {
        return Err(LexiconInstallError::Manifest(format!(
            "`{key}` must be a bare file name"
        )));
    }
    Ok(name)
}

fn is_lowercase_hex(text: &str) -> bool {
    text.len() == 64
        && text
            .chars()
            .all(|character| character.is_ascii_digit() || ('a'..='f').contains(&character))
}

/// Installs, verifies, and removes the English Hunspell dictionary.
pub struct LexiconInstaller {
    root: PathBuf,
    manifest: LexiconManifest,
}

impl LexiconInstaller {
    /// `root` is normally `$XDG_DATA_HOME/overglot/lexicon`.
    pub fn new(root: impl Into<PathBuf>, manifest: LexiconManifest) -> Self {
        Self {
            root: root.into(),
            manifest,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn manifest(&self) -> &LexiconManifest {
        &self.manifest
    }

    /// Where the pinned archive lives.
    pub fn archive_path(&self) -> PathBuf {
        self.root
            .join(self.manifest.archive_file().unwrap_or("lexicon.zip"))
    }

    /// The affix-rule file served to the checker.
    pub fn aff_path(&self) -> PathBuf {
        self.root.join(&self.manifest.artifact_aff)
    }

    /// The dictionary file served to the checker.
    pub fn dic_path(&self) -> PathBuf {
        self.root.join(&self.manifest.artifact_dic)
    }

    /// Whether the verified archive and its unpacked dictionary files are in
    /// place.
    pub fn verify(&self) -> bool {
        file_has_digest(
            &self.archive_path(),
            self.manifest.size,
            &self.manifest.sha256,
        ) && self.aff_path().is_file()
            && self.dic_path().is_file()
    }

    /// Installs the pinned archive and unpacks its dictionary files when
    /// they are missing or the archive is absent or mismatched. Returns
    /// whether a verified dictionary is in place afterwards; `Ok(false)`
    /// with `allow_download == false` simply means it is absent.
    pub fn install(&self, allow_download: bool) -> Result<bool, LexiconInstallError> {
        self.install_with_downloader(&HttpDownloader, allow_download)
    }

    /// [`Self::install`] with an injected download source, mirroring the
    /// model manager's test seam.
    pub fn install_with_downloader(
        &self,
        downloader: &dyn Downloader,
        allow_download: bool,
    ) -> Result<bool, LexiconInstallError> {
        if !file_has_digest(
            &self.archive_path(),
            self.manifest.size,
            &self.manifest.sha256,
        ) {
            if !allow_download {
                return Ok(false);
            }
            let sha256 = self.manifest.sha256.clone();
            download_verified(
                downloader,
                &self.manifest.artifact_url,
                &self.archive_path(),
                self.manifest.archive_file().unwrap_or("lexicon.zip"),
                self.manifest.size,
                &sha256,
                &mut |_, _| {},
            )
            .map_err(map_model_error)?;
        }
        if self.aff_path().is_file() && self.dic_path().is_file() {
            return Ok(true);
        }
        self.unpack()
    }

    /// Extracts the manifest's dictionary files from the verified archive.
    fn unpack(&self) -> Result<bool, LexiconInstallError> {
        let archive = File::open(self.archive_path())
            .map_err(|error| LexiconInstallError::Archive(format!("cannot reopen: {error}")))?;
        let mut zip = zip::ZipArchive::new(archive)
            .map_err(|error| LexiconInstallError::Archive(error.to_string()))?;
        for (source, dest) in [
            (&self.manifest.artifact_aff, self.aff_path()),
            (&self.manifest.artifact_dic, self.dic_path()),
        ] {
            let mut entry = zip
                .by_name(source)
                .map_err(|error| LexiconInstallError::Archive(format!("{source}: {error}")))?;
            let temporary = dest.with_file_name(format!(
                ".{}.tmp",
                dest.file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("dictionary")
            ));
            let result = (|| -> Result<(), LexiconInstallError> {
                let mut file = File::create(&temporary).map_err(io_error)?;
                std::io::copy(&mut entry, &mut file).map_err(io_error)?;
                file.sync_all().map_err(io_error)?;
                drop(file);
                fs::rename(&temporary, &dest).map_err(io_error)
            })();
            if let Err(error) = result {
                let _ = fs::remove_file(&temporary);
                return Err(error);
            }
        }
        Ok(true)
    }

    /// Removes the installed archive and dictionary files. The filter fails
    /// open until the dictionary is installed again.
    pub fn remove(&self) -> Result<(), LexiconInstallError> {
        for path in [self.aff_path(), self.dic_path(), self.archive_path()] {
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(LexiconInstallError::Io(error.to_string())),
            }
        }
        Ok(())
    }
}

fn map_model_error(error: ModelError) -> LexiconInstallError {
    match error {
        ModelError::Offline => LexiconInstallError::Offline,
        ModelError::Download(message) => LexiconInstallError::Download(message),
        ModelError::SizeMismatch {
            expected, actual, ..
        } => LexiconInstallError::SizeMismatch {
            file: "archive".to_owned(),
            expected,
            actual,
        },
        ModelError::ChecksumMismatch {
            expected, actual, ..
        } => LexiconInstallError::ChecksumMismatch {
            file: "archive".to_owned(),
            expected,
            actual,
        },
        ModelError::Io(message) => LexiconInstallError::Io(message),
        other => LexiconInstallError::Download(other.to_string()),
    }
}

fn io_error(error: std::io::Error) -> LexiconInstallError {
    LexiconInstallError::Io(error.to_string())
}

/// `$XDG_DATA_HOME/overglot/lexicon`, mirroring [`crate::models::default_models_root`].
/// `OVERGLOT_LEXICON_ROOT` overrides the location for tests and development.
pub fn default_lexicon_root() -> PathBuf {
    if let Some(root) = std::env::var_os("OVERGLOT_LEXICON_ROOT") {
        return PathBuf::from(root);
    }
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from(".local/share"));
    data_home.join("overglot/lexicon")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const AFF: &str = "SET UTF-8\nTRY esianrtolcdugmphbyfvkwz\nSFX S Y 1\nSFX S 0 s .\n";
    const DIC: &str = "3\nsaboteur/SM\nambulance\ntruck\n";

    fn manifest_for(archive: &[u8]) -> LexiconManifest {
        use sha2::{Digest, Sha256};
        let sha = {
            let digest = Sha256::digest(archive);
            digest
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        };
        LexiconManifest {
            artifact_url: "https://example.invalid/dict/hunspell-en_US.zip".to_owned(),
            artifact_aff: "en_US.aff".to_owned(),
            artifact_dic: "en_US.dic".to_owned(),
            size: archive.len() as u64,
            sha256: sha,
        }
    }

    /// Builds an in-memory Hunspell archive with the aff/dic pair.
    fn fixture_archive() -> Vec<u8> {
        let cursor = std::io::Cursor::new(Vec::new());
        let mut zip = zip::ZipWriter::new(cursor);
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("en_US.aff", options).unwrap();
        zip.write_all(AFF.as_bytes()).unwrap();
        zip.start_file("en_US.dic", options).unwrap();
        zip.write_all(DIC.as_bytes()).unwrap();
        zip.finish().unwrap().into_inner()
    }

    /// A downloader that serves `content` and records how often it was used.
    struct FakeDownloader {
        content: Vec<u8>,
        calls: std::sync::atomic::AtomicUsize,
    }

    impl FakeDownloader {
        fn serving(content: Vec<u8>) -> Self {
            Self {
                content,
                calls: std::sync::atomic::AtomicUsize::new(0),
            }
        }

        fn calls(&self) -> usize {
            self.calls.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    impl Downloader for FakeDownloader {
        fn download(
            &self,
            _url: &str,
            writer: &mut dyn Write,
            _progress: &mut dyn FnMut(u64, Option<u64>),
        ) -> Result<(), ModelError> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            writer
                .write_all(&self.content)
                .map_err(|error| ModelError::Io(error.to_string()))
        }
    }

    fn installer_with(
        root: &Path,
        manifest: &LexiconManifest,
    ) -> (LexiconInstaller, FakeDownloader) {
        (
            LexiconInstaller::new(root, manifest.clone()),
            FakeDownloader::serving(fixture_archive()),
        )
    }

    #[test]
    fn bundled_manifest_parses_with_the_pinned_facts() {
        let manifest = LexiconManifest::bundled().expect("the bundled manifest parses");
        assert_eq!(manifest.size, 187_271);
        assert_eq!(
            manifest.sha256,
            "ac8e73310e951d88c52c2cf2ba54ceaca34f8486a81630ac8a75dc5f931179f9"
        );
        assert!(
            manifest
                .artifact_url
                .ends_with("hunspell-en_US-2026.02.25.zip")
        );
        assert_eq!(manifest.artifact_aff, "en_US.aff");
        assert_eq!(manifest.artifact_dic, "en_US.dic");
    }

    #[test]
    fn parse_manifest_rejects_missing_or_invalid_fields() {
        assert!(LexiconManifest::from_toml_str("").is_err());
        assert!(LexiconManifest::from_toml_str("[lexicon]\nsize = 1\n").is_err());
        assert!(
            LexiconManifest::from_toml_str(
                "[lexicon]\nartifact_url = \"ftp://x/y\"\nsize = 1\nsha256 = \"\"\n"
            )
            .is_err()
        );
        assert!(
            LexiconManifest::from_toml_str(&format!(
                "[lexicon]\nartifact_url = \"https://x/y\"\nsize = 1\nsha256 = \"{}\"\n",
                "a".repeat(64)
            ))
            .is_err()
        );
        assert!(LexiconManifest::from_toml_str(&format!(
            "[lexicon]\nartifact_url = \"https://x/y\"\nartifact_aff = \"../evil\"\nartifact_dic = \"d\"\nsize = 1\nsha256 = \"{}\"\n",
            "a".repeat(64)
        ))
        .is_err());
    }

    #[test]
    fn install_downloads_verifies_and_unpacks_the_pinned_archive() {
        let dir = tempfile::tempdir().unwrap();
        let archive = fixture_archive();
        let manifest = manifest_for(&archive);
        let (installer, downloader) = installer_with(dir.path(), &manifest);

        assert!(!installer.verify());
        let ready = installer
            .install_with_downloader(&downloader, true)
            .unwrap();
        assert!(ready);
        assert_eq!(downloader.calls(), 1);
        assert!(installer.verify());
        assert_eq!(std::fs::read(installer.aff_path()).unwrap(), AFF.as_bytes());
        assert_eq!(std::fs::read(installer.dic_path()).unwrap(), DIC.as_bytes());
    }

    #[test]
    fn an_installed_archive_skips_the_network() {
        let dir = tempfile::tempdir().unwrap();
        let archive = fixture_archive();
        let manifest = manifest_for(&archive);
        let (installer, downloader) = installer_with(dir.path(), &manifest);
        installer
            .install_with_downloader(&downloader, true)
            .unwrap();

        let (reinstalled, _) = installer_with(dir.path(), &manifest);
        assert!(
            reinstalled
                .install_with_downloader(&downloader, true)
                .unwrap()
        );
        assert_eq!(
            downloader.calls(),
            1,
            "a verified dictionary needs no download"
        );
    }

    #[test]
    fn missing_unpacked_files_are_restored_from_the_archive() {
        let dir = tempfile::tempdir().unwrap();
        let archive = fixture_archive();
        let manifest = manifest_for(&archive);
        let (installer, downloader) = installer_with(dir.path(), &manifest);
        installer
            .install_with_downloader(&downloader, true)
            .unwrap();

        std::fs::remove_file(installer.dic_path()).unwrap();
        assert!(!installer.verify());
        let (again, _) = installer_with(dir.path(), &manifest);
        assert!(again.install_with_downloader(&downloader, true).unwrap());
        assert_eq!(std::fs::read(installer.dic_path()).unwrap(), DIC.as_bytes());
    }

    #[test]
    fn a_checksum_mismatch_discards_the_download() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = manifest_for(&fixture_archive());
        let (installer, _) = installer_with(dir.path(), &manifest);

        // Same byte length as the pinned archive, different content: only
        // the checksum can catch this.
        let mut tampered = fixture_archive();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xff;
        let error = installer
            .install_with_downloader(&FakeDownloader::serving(tampered), true)
            .unwrap_err();
        assert!(matches!(
            error,
            LexiconInstallError::ChecksumMismatch { .. }
        ));
        assert!(!installer.verify());
        assert!(
            !installer.aff_path().exists(),
            "nothing is installed from a bad archive"
        );
    }

    #[test]
    fn an_offline_download_installs_nothing() {
        struct OfflineDownloader;
        impl Downloader for OfflineDownloader {
            fn download(
                &self,
                _url: &str,
                _writer: &mut dyn Write,
                _progress: &mut dyn FnMut(u64, Option<u64>),
            ) -> Result<(), ModelError> {
                Err(ModelError::Offline)
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let manifest = manifest_for(&fixture_archive());
        let installer = LexiconInstaller::new(dir.path(), manifest);

        let error = installer
            .install_with_downloader(&OfflineDownloader, true)
            .unwrap_err();
        assert_eq!(error, LexiconInstallError::Offline);
        assert!(!installer.aff_path().exists());
    }

    #[test]
    fn without_download_permission_a_missing_dictionary_stays_absent() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = manifest_for(&fixture_archive());
        let (installer, _) = installer_with(dir.path(), &manifest);
        assert!(
            !installer
                .install_with_downloader(&FakeDownloader::serving(fixture_archive()), false)
                .unwrap()
        );
        assert!(!installer.aff_path().exists());
    }

    #[test]
    fn remove_clears_an_installed_dictionary() {
        let dir = tempfile::tempdir().unwrap();
        let archive = fixture_archive();
        let manifest = manifest_for(&archive);
        let (installer, downloader) = installer_with(dir.path(), &manifest);
        installer
            .install_with_downloader(&downloader, true)
            .unwrap();
        installer.remove().unwrap();
        assert!(!installer.verify());
        installer.remove().unwrap();
    }
}
