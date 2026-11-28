//! Lexicon embedding logic shared by the build script and the crate tests.
//!
//! The build script (`build.rs`) includes this file as a module and turns the
//! returned outcome into cargo directives; the crate's unit tests include the
//! same file to exercise every path without running cargo. Keep this module
//! free of `crate::` paths and build-script-only APIs (environment plumbing,
//! `cargo:` directives) so both include sites compile it unchanged.

use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

/// The pinned word-list facts recorded in `data/lexicon.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LexiconManifest {
    /// Expected byte size of the normalized word list.
    pub size: u64,
    /// Expected lowercase hex SHA-256 of the normalized word list.
    pub sha256: String,
}

/// Everything that can prevent the fetched list from being embedded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LexiconError {
    Manifest(String),
    /// The fetched list file does not exist.
    Missing,
    /// The fetched list exists but is empty.
    Empty,
    SizeMismatch {
        expected: u64,
        actual: u64,
    },
    ChecksumMismatch {
        expected: String,
        actual: String,
    },
    Io(String),
}

impl std::fmt::Display for LexiconError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Manifest(reason) => write!(f, "lexicon manifest is invalid: {reason}"),
            Self::Missing => {
                write!(
                    f,
                    "fetched word list is missing; run scripts/fetch-lexicon.sh"
                )
            }
            Self::Empty => write!(f, "fetched word list is empty"),
            Self::SizeMismatch { expected, actual } => {
                write!(
                    f,
                    "word list size mismatch: expected {expected}, got {actual}"
                )
            }
            Self::ChecksumMismatch { expected, actual } => {
                write!(
                    f,
                    "word list checksum mismatch: expected {expected}, got {actual}"
                )
            }
            Self::Io(reason) => write!(f, "word list I/O failed: {reason}"),
        }
    }
}

/// What the build script should embed for the lexicon lookup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmbedOutcome {
    /// A verified word list was copied to the destination.
    Embedded,
    /// An empty fallback was written because the list is unusable; OCR
    /// fails open and the filter stays disabled.
    Fallback { reason: LexiconError },
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

fn is_lowercase_hex(text: &str) -> bool {
    text.len() == 64
        && text
            .chars()
            .all(|character| character.is_ascii_digit() || ('a'..='f').contains(&character))
}

/// Parses the `[lexicon]` table of `data/lexicon.toml`.
pub fn parse_manifest(text: &str) -> Result<LexiconManifest, LexiconError> {
    let value: toml::Value =
        toml::from_str(text).map_err(|error| LexiconError::Manifest(error.to_string()))?;
    let lexicon = value
        .get("lexicon")
        .ok_or_else(|| LexiconError::Manifest("missing [lexicon] table".to_owned()))?;
    let size = lexicon
        .get("size")
        .and_then(toml::Value::as_integer)
        .ok_or_else(|| LexiconError::Manifest("missing integer `size`".to_owned()))?;
    if size < 0 {
        return Err(LexiconError::Manifest(
            "`size` must not be negative".to_owned(),
        ));
    }
    let sha256 = lexicon
        .get("sha256")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| LexiconError::Manifest("missing string `sha256`".to_owned()))?
        .to_owned();
    if !is_lowercase_hex(&sha256) {
        return Err(LexiconError::Manifest(
            "`sha256` must be 64 lowercase hex characters".to_owned(),
        ));
    }
    Ok(LexiconManifest {
        size: size as u64,
        sha256,
    })
}

/// Checks the fetched list against the manifest: present, non-empty, and
/// matching size and checksum.
pub fn verify(path: &Path, manifest: &LexiconManifest) -> Result<(), LexiconError> {
    let bytes = fs::read(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            LexiconError::Missing
        } else {
            LexiconError::Io(error.to_string())
        }
    })?;
    if bytes.is_empty() {
        return Err(LexiconError::Empty);
    }
    let actual_size = bytes.len() as u64;
    if actual_size != manifest.size {
        return Err(LexiconError::SizeMismatch {
            expected: manifest.size,
            actual: actual_size,
        });
    }
    let actual_sha = sha256_hex(&bytes);
    if actual_sha != manifest.sha256 {
        return Err(LexiconError::ChecksumMismatch {
            expected: manifest.sha256.clone(),
            actual: actual_sha,
        });
    }
    Ok(())
}

fn write_empty_fallback(dest: &Path) -> Result<(), LexiconError> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|error| LexiconError::Io(error.to_string()))?;
    }
    fs::write(dest, b"").map_err(|error| LexiconError::Io(error.to_string()))
}

/// Copies the verified word list to `dest`, or writes an empty fallback when
/// the manifest or the list is unusable. With `require` set (release builds
/// pass `OVERGLOT_REQUIRE_LEXICON=1`) an unusable list is an error instead.
pub fn embed(
    source: &Path,
    manifest_path: &Path,
    dest: &Path,
    require: bool,
) -> Result<EmbedOutcome, LexiconError> {
    let verified = (|| {
        let text = fs::read_to_string(manifest_path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                LexiconError::Missing
            } else {
                LexiconError::Io(error.to_string())
            }
        })?;
        let manifest = parse_manifest(&text)?;
        verify(source, &manifest)
    })();
    match verified {
        Ok(()) => {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|error| LexiconError::Io(error.to_string()))?;
            }
            fs::copy(source, dest).map_err(|error| LexiconError::Io(error.to_string()))?;
            Ok(EmbedOutcome::Embedded)
        }
        Err(reason) => {
            if require {
                Err(reason)
            } else {
                write_empty_fallback(dest)?;
                Ok(EmbedOutcome::Fallback { reason })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const CONTENT: &str = "ambulance\nsaboteurs\n";

    fn manifest_text(sha: &str, size: u64) -> String {
        format!("[lexicon]\nsize = {size}\nsha256 = \"{sha}\"\n")
    }

    /// Creates a directory with `content` in `en-35.txt` (when given) and a
    /// manifest claiming `sha`/`size`.
    fn setup(content: Option<&str>, sha: &str, size: u64) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        if let Some(content) = content {
            std::fs::write(dir.path().join("en-35.txt"), content).unwrap();
        }
        std::fs::write(dir.path().join("lexicon.toml"), manifest_text(sha, size)).unwrap();
        dir
    }

    #[test]
    fn parse_manifest_reads_size_and_checksum() {
        let manifest = parse_manifest(&manifest_text(&"a".repeat(64), 123)).unwrap();
        assert_eq!(manifest.size, 123);
        assert_eq!(manifest.sha256, "a".repeat(64));
    }

    #[test]
    fn parse_manifest_rejects_missing_fields_and_bad_hex() {
        assert!(parse_manifest("").is_err());
        assert!(parse_manifest("size = 1\n").is_err());
        assert!(parse_manifest("[lexicon]\nsize = 1\n").is_err());
        assert!(parse_manifest("[lexicon]\nsha256 = \"zz\"\n").is_err());
        assert!(parse_manifest("[lexicon]\nsize = -1\nsha256 = \"\"\n").is_err());
        assert!(parse_manifest("[lexicon]\nsize = 1\nsha256 = \"\"\n").is_err());
    }

    #[test]
    fn embed_copies_a_verified_list() {
        let sha = sha256_hex(CONTENT.as_bytes());
        let dir = setup(Some(CONTENT), &sha, CONTENT.len() as u64);
        let dest = dir.path().join("out").join("en-35.txt");
        let outcome = embed(
            &dir.path().join("en-35.txt"),
            &dir.path().join("lexicon.toml"),
            &dest,
            false,
        )
        .unwrap();
        assert_eq!(outcome, EmbedOutcome::Embedded);
        assert_eq!(std::fs::read(&dest).unwrap(), CONTENT.as_bytes());
    }

    #[test]
    fn embed_missing_list_writes_empty_fallback() {
        let sha = sha256_hex(CONTENT.as_bytes());
        let dir = setup(None, &sha, CONTENT.len() as u64);
        let dest = dir.path().join("out").join("en-35.txt");
        let outcome = embed(
            &dir.path().join("en-35.txt"),
            &dir.path().join("lexicon.toml"),
            &dest,
            false,
        )
        .unwrap();
        assert_eq!(
            outcome,
            EmbedOutcome::Fallback {
                reason: LexiconError::Missing
            }
        );
        assert!(dest.exists());
        assert!(std::fs::read(&dest).unwrap().is_empty());
    }

    #[test]
    fn embed_checksum_mismatch_overwrites_stale_embed_with_fallback() {
        let sha = sha256_hex(CONTENT.as_bytes());
        let dir = setup(Some("tampered\n"), &sha, "tampered\n".len() as u64);
        let dest = dir.path().join("stale-en-35.txt");
        std::fs::write(&dest, b"stale embed").unwrap();
        let outcome = embed(
            &dir.path().join("en-35.txt"),
            &dir.path().join("lexicon.toml"),
            &dest,
            false,
        )
        .unwrap();
        assert!(matches!(
            outcome,
            EmbedOutcome::Fallback {
                reason: LexiconError::ChecksumMismatch { .. }
            }
        ));
        assert!(std::fs::read(&dest).unwrap().is_empty());
    }

    #[test]
    fn embed_size_mismatch_writes_empty_fallback() {
        let sha = sha256_hex(CONTENT.as_bytes());
        let dir = setup(Some(CONTENT), &sha, 1);
        let dest = dir.path().join("out").join("en-35.txt");
        let outcome = embed(
            &dir.path().join("en-35.txt"),
            &dir.path().join("lexicon.toml"),
            &dest,
            false,
        )
        .unwrap();
        assert!(matches!(
            outcome,
            EmbedOutcome::Fallback {
                reason: LexiconError::SizeMismatch { .. }
            }
        ));
        assert!(std::fs::read(&dest).unwrap().is_empty());
    }

    #[test]
    fn embed_empty_list_writes_empty_fallback() {
        let sha = sha256_hex(b"");
        let dir = setup(Some(""), &sha, 0);
        let dest = dir.path().join("out").join("en-35.txt");
        let outcome = embed(
            &dir.path().join("en-35.txt"),
            &dir.path().join("lexicon.toml"),
            &dest,
            false,
        )
        .unwrap();
        assert_eq!(
            outcome,
            EmbedOutcome::Fallback {
                reason: LexiconError::Empty
            }
        );
    }

    #[test]
    fn embed_missing_manifest_fails_open() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("en-35.txt");
        std::fs::write(&source, "words\n").unwrap();
        let dest = dir.path().join("out").join("en-35.txt");
        let outcome = embed(&source, &dir.path().join("absent.toml"), &dest, false).unwrap();
        assert_eq!(
            outcome,
            EmbedOutcome::Fallback {
                reason: LexiconError::Missing
            }
        );
        assert!(std::fs::read(&dest).unwrap().is_empty());
    }

    #[test]
    fn required_build_fails_on_missing_list() {
        let sha = sha256_hex(CONTENT.as_bytes());
        let dir = setup(None, &sha, CONTENT.len() as u64);
        let dest = dir.path().join("out").join("en-35.txt");
        let error = embed(
            &dir.path().join("en-35.txt"),
            &dir.path().join("lexicon.toml"),
            &dest,
            true,
        )
        .unwrap_err();
        assert_eq!(error, LexiconError::Missing);
        assert!(!dest.exists());
    }

    #[test]
    fn required_build_fails_on_checksum_mismatch() {
        let sha = sha256_hex(CONTENT.as_bytes());
        let dir = setup(Some("tampered\n"), &sha, "tampered\n".len() as u64);
        let dest = dir.path().join("out").join("en-35.txt");
        let error = embed(
            &dir.path().join("en-35.txt"),
            &dir.path().join("lexicon.toml"),
            &dest,
            true,
        )
        .unwrap_err();
        assert!(matches!(error, LexiconError::ChecksumMismatch { .. }));
    }

    #[test]
    fn verify_reports_missing_path() {
        let manifest = LexiconManifest {
            size: 1,
            sha256: "0".repeat(64),
        };
        let error = verify(Path::new("/nonexistent/en-35.txt"), &manifest).unwrap_err();
        assert_eq!(error, LexiconError::Missing);
    }

    #[test]
    fn fixtures_use_realistic_paths() {
        // Guards against accidental renames of the data files.
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let data = manifest_dir.join("data");
        assert!(data.join("lexicon.toml").is_file());
        let text = std::fs::read_to_string(data.join("lexicon.toml")).unwrap();
        let manifest = parse_manifest(&text).unwrap();
        assert_eq!(
            manifest,
            LexiconManifest {
                size: 345_191,
                sha256: "19de9d39474325ad82ad6a4997d2de1493a3f22256f930c0c0ece7eb00ae6194"
                    .to_owned(),
            }
        );
    }
}
