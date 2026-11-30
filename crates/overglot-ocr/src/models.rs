use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

/// The model manifest embedded in the binary.
const BUNDLED_MANIFEST: &str = include_str!("../models/ppocrv6-small.toml");

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct ModelFile {
    /// Relative destination under the engine directory.
    pub dest: String,
    pub url: String,
    /// Lowercase hex SHA-256 of the file.
    pub sha256: String,
    pub size: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct ModelManifest {
    pub version: u32,
    pub engine: String,
    pub files: Vec<ModelFile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelStatus {
    Missing,
    Partial,
    Ready,
    Corrupt { file: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelPaths {
    pub det_dir: PathBuf,
    pub rec_dir: PathBuf,
}

/// A source of model bytes. The real implementation is HTTP; tests inject a
/// deterministic fake so download, checksum, and interruption paths are
/// exercised without the network.
pub trait Downloader: Send + Sync {
    fn download(
        &self,
        url: &str,
        writer: &mut dyn Write,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<(), ModelError>;
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ModelError {
    #[error("model files are missing: {missing:?}")]
    MissingModels { missing: Vec<String> },
    #[error("checksum mismatch for {file}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        file: String,
        expected: String,
        actual: String,
    },
    #[error("size mismatch for {file}: expected {expected}, got {actual}")]
    SizeMismatch {
        file: String,
        expected: u64,
        actual: u64,
    },
    #[error("model download failed: {0}")]
    Download(String),
    #[error("no network connection while downloading models")]
    Offline,
    #[error("model manifest is invalid: {0}")]
    Manifest(String),
    #[error("model installation failed: {0}")]
    Io(String),
}

impl ModelManifest {
    pub fn bundled() -> Result<Self, ModelError> {
        Self::from_toml_str(BUNDLED_MANIFEST)
    }

    pub fn from_toml_str(input: &str) -> Result<Self, ModelError> {
        let manifest: Self =
            toml::from_str(input).map_err(|error| ModelError::Manifest(error.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    fn validate(&self) -> Result<(), ModelError> {
        if self.version != 1 {
            return Err(ModelError::Manifest(format!(
                "unsupported manifest version {}",
                self.version
            )));
        }
        if self.engine.trim().is_empty()
            || self.engine.contains('/')
            || self.engine.contains('\\')
            || self.engine == ".."
        {
            return Err(ModelError::Manifest("invalid engine directory".into()));
        }
        if self.files.is_empty() {
            return Err(ModelError::Manifest("manifest has no files".into()));
        }
        for file in &self.files {
            let path = Path::new(&file.dest);
            if path.is_absolute()
                || path
                    .components()
                    .any(|component| !matches!(component, Component::Normal(_)))
            {
                return Err(ModelError::Manifest(format!(
                    "unsafe destination {}",
                    file.dest
                )));
            }
            if !file.url.starts_with("https://") && !file.url.starts_with("http://") {
                return Err(ModelError::Manifest(format!(
                    "unsupported URL for {}",
                    file.dest
                )));
            }
            if file.size == 0 {
                return Err(ModelError::Manifest(format!("empty file {}", file.dest)));
            }
            if file.sha256.len() != 64 || !file.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(ModelError::Manifest(format!(
                    "invalid SHA-256 for {}",
                    file.dest
                )));
            }
        }
        Ok(())
    }
}

/// Installs, verifies, and removes the OCR model files.
#[derive(Clone)]
pub struct ModelManager {
    root: PathBuf,
    manifest: ModelManifest,
    bundled_root: Option<PathBuf>,
}

impl ModelManager {
    /// `models_root` is normally `$XDG_DATA_HOME/overglot/models`; the manifest
    /// engine name is appended.
    pub fn new(models_root: impl Into<PathBuf>, manifest: ModelManifest) -> Self {
        let models_root = models_root.into();
        Self {
            root: models_root.join(&manifest.engine),
            manifest,
            bundled_root: None,
        }
    }

    pub fn with_bundled_root(mut self, bundled_root: impl Into<PathBuf>) -> Self {
        self.bundled_root = Some(bundled_root.into());
        self
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn manifest(&self) -> &ModelManifest {
        &self.manifest
    }

    pub fn status(&self) -> ModelStatus {
        let mut any = false;
        let mut all = true;
        for file in &self.manifest.files {
            let path = self.root.join(&file.dest);
            match fs::metadata(&path) {
                Ok(metadata) => {
                    any = true;
                    if metadata.len() != file.size {
                        return ModelStatus::Corrupt {
                            file: file.dest.clone(),
                        };
                    }
                }
                Err(_) => {
                    all = false;
                }
            }
        }
        if !any {
            ModelStatus::Missing
        } else if all {
            ModelStatus::Ready
        } else {
            ModelStatus::Partial
        }
    }

    /// Checks every file's size and SHA-256. Returns `MissingModels` when any
    /// file is absent.
    pub fn verify(&self) -> Result<(), ModelError> {
        self.verify_with_root(&self.root)
    }

    fn verify_with_root(&self, root: &Path) -> Result<(), ModelError> {
        let mut missing = Vec::new();
        for file in &self.manifest.files {
            let path = root.join(&file.dest);
            let bytes = match fs::read(&path) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    missing.push(file.dest.clone());
                    continue;
                }
                Err(error) => return Err(ModelError::Io(error.to_string())),
            };
            if bytes.len() as u64 != file.size {
                return Err(ModelError::SizeMismatch {
                    file: file.dest.clone(),
                    expected: file.size,
                    actual: bytes.len() as u64,
                });
            }
            let actual = hex_digest(&bytes);
            if actual != file.sha256.to_ascii_lowercase() {
                return Err(ModelError::ChecksumMismatch {
                    file: file.dest.clone(),
                    expected: file.sha256.clone(),
                    actual,
                });
            }
        }
        if missing.is_empty() {
            Ok(())
        } else {
            Err(ModelError::MissingModels { missing })
        }
    }

    /// Returns the directories expected by the OCR engine only when every file
    /// exists with the right size.
    pub fn paths(&self) -> Option<ModelPaths> {
        if self.status() != ModelStatus::Ready {
            return None;
        }
        Some(ModelPaths {
            det_dir: self.root.join("small_det"),
            rec_dir: self.root.join("small_rec"),
        })
    }

    pub fn install(
        &self,
        downloader: &dyn Downloader,
        allow_download: bool,
    ) -> Result<(), ModelError> {
        self.install_with_progress(downloader, allow_download, &mut |_, _, _| {})
    }

    /// Installs from a bundled copy when possible, otherwise downloads each
    /// missing/corrupt file to a temporary file, verifies it, and renames it
    /// into place.
    pub fn install_with_progress(
        &self,
        downloader: &dyn Downloader,
        allow_download: bool,
        progress: &mut dyn FnMut(&str, u64, Option<u64>),
    ) -> Result<(), ModelError> {
        if self.verify().is_ok() {
            return Ok(());
        }

        if let Some(bundled) = &self.bundled_root
            && self.verify_with_root(bundled).is_ok()
        {
            for file in &self.manifest.files {
                let source = bundled.join(&file.dest);
                let dest = self.root.join(&file.dest);
                self.atomic_copy(&source, &dest)?;
            }
            return self.verify();
        }

        if !allow_download {
            let missing = self
                .manifest
                .files
                .iter()
                .filter(|file| !self.file_matches(&self.root.join(&file.dest), file))
                .map(|file| file.dest.clone())
                .collect();
            return Err(ModelError::MissingModels { missing });
        }

        for file in &self.manifest.files {
            let dest = self.root.join(&file.dest);
            if self.file_matches(&dest, file) {
                continue;
            }
            self.download_file(downloader, file, progress)?;
        }
        self.verify()
    }

    fn download_file(
        &self,
        downloader: &dyn Downloader,
        file: &ModelFile,
        progress: &mut dyn FnMut(&str, u64, Option<u64>),
    ) -> Result<(), ModelError> {
        let dest = self.root.join(&file.dest);
        let sha256 = file.sha256.to_ascii_lowercase();
        download_verified(
            downloader,
            &file.url,
            &dest,
            &file.dest,
            file.size,
            &sha256,
            &mut |done, total| progress(&file.dest, done, total),
        )
    }

    fn atomic_copy(&self, source: &Path, dest: &Path) -> Result<(), ModelError> {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(io_error)?;
        }
        let temp = temp_path(dest);
        fs::copy(source, &temp).map_err(io_error)?;
        fs::rename(&temp, dest).map_err(io_error)?;
        Ok(())
    }

    fn file_matches(&self, path: &Path, file: &ModelFile) -> bool {
        file_has_digest(path, file.size, &file.sha256.to_ascii_lowercase())
    }

    /// Removes the engine directory. OCR remains unavailable until reinstall.
    pub fn remove(&self) -> Result<(), ModelError> {
        match fs::remove_dir_all(&self.root) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(ModelError::Io(error.to_string())),
        }
    }
}

/// Downloads a file over HTTPS with `reqwest` (blocking).
#[derive(Debug, Default)]
pub struct HttpDownloader;

impl HttpDownloader {
    pub fn new() -> Self {
        Self
    }
}

impl Downloader for HttpDownloader {
    fn download(
        &self,
        url: &str,
        writer: &mut dyn Write,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<(), ModelError> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(600))
            .user_agent(format!("overglot/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(map_reqwest)?;
        let mut response = client.get(url).send().map_err(map_reqwest)?;
        if !response.status().is_success() {
            return Err(ModelError::Download(format!(
                "HTTP {} for {url}",
                response.status()
            )));
        }
        let total = response.content_length();
        let mut done = 0u64;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = response
                .read(&mut buffer)
                .map_err(|error| ModelError::Download(error.to_string()))?;
            if read == 0 {
                break;
            }
            writer
                .write_all(&buffer[..read])
                .map_err(|error| ModelError::Io(error.to_string()))?;
            done += read as u64;
            progress(done, total);
        }
        Ok(())
    }
}

pub fn default_models_root() -> PathBuf {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from(".local/share"));
    data_home.join("overglot/models")
}

/// Whether `path` exists with exactly `expected_size` bytes and the expected
/// lowercase hex SHA-256.
pub(crate) fn file_has_digest(path: &Path, expected_size: u64, expected_sha256: &str) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    bytes.len() as u64 == expected_size && hex_digest(&bytes) == expected_sha256
}

/// Downloads `url` into `dest` through a temporary file, verifying the byte
/// size and SHA-256 before the atomic rename. `file_label` names the file in
/// error messages. A failed download leaves `dest` untouched and removes the
/// temporary file.
pub(crate) fn download_verified(
    downloader: &dyn Downloader,
    url: &str,
    dest: &Path,
    file_label: &str,
    expected_size: u64,
    expected_sha256: &str,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<(), ModelError> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(io_error)?;
    }
    let temp = temp_path(dest);
    let result = (|| -> Result<(), ModelError> {
        let mut handle = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(io_error)?;
        let mut hashing = HashingWriter::new(&mut handle);
        downloader.download(url, &mut hashing, progress)?;
        let (bytes, digest) = hashing.finish().map_err(io_error)?;
        handle.sync_all().map_err(io_error)?;
        if bytes != expected_size {
            return Err(ModelError::SizeMismatch {
                file: file_label.to_owned(),
                expected: expected_size,
                actual: bytes,
            });
        }
        if digest != expected_sha256 {
            return Err(ModelError::ChecksumMismatch {
                file: file_label.to_owned(),
                expected: expected_sha256.to_owned(),
                actual: digest,
            });
        }
        fs::rename(&temp, dest).map_err(io_error)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn map_reqwest(error: reqwest::Error) -> ModelError {
    if error.is_connect() || error.is_timeout() {
        ModelError::Offline
    } else {
        ModelError::Download(error.to_string())
    }
}

fn io_error(error: std::io::Error) -> ModelError {
    ModelError::Io(error.to_string())
}

fn hex_digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn temp_path(dest: &Path) -> PathBuf {
    let file_name = dest
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("model");
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    dest.with_file_name(format!(".{file_name}.tmp.{}.{nonce}", std::process::id()))
}

struct HashingWriter<W: Write> {
    inner: W,
    hasher: Sha256,
    bytes: u64,
}

impl<W: Write> HashingWriter<W> {
    fn new(inner: W) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
            bytes: 0,
        }
    }

    fn finish(mut self) -> std::io::Result<(u64, String)> {
        self.inner.flush()?;
        Ok((self.bytes, format!("{:x}", self.hasher.finalize())))
    }
}

impl<W: Write> Write for HashingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let written = self.inner.write(buf)?;
        self.hasher.update(&buf[..written]);
        self.bytes += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}
