//! The prebuilt `translateLocally` engine artifact: the pinned catalog, the
//! verified `.deb` extractor and installer, and the runtime resolver.
//!
//! Nothing in this module compiles C++. The engine is a third-party binary
//! downloaded through the settings button and installed under the Bergamot
//! data directory. The catalog records the archive and the extracted binary
//! hashes so a changed upstream artifact fails closed.

use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
};

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};

use crate::models::{
    BergamotModelError, Downloader, default_bergamot_root, download_verified, hex_digest,
};

/// The installed engine binary name. The catalog, installer, resolver, and
/// sidecar all use this name.
pub const ENGINE_BINARY_NAME: &str = "translateLocally";

/// The engine catalog embedded in the application.
const BUNDLED_ENGINE_CATALOG: &str = include_str!("../data/engine.toml");

/// A bound on the extracted binary so a corrupt archive cannot force a huge
/// allocation.
const MAX_BINARY_BYTES: u64 = 256 * 1024 * 1024;

/// A pinned prebuilt engine artifact for one platform.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct EngineArtifact {
    /// Upstream project, for example `XapaJIaMnu/translateLocally`.
    pub project: String,
    /// SPDX identifier of the upstream application.
    pub license: String,
    /// The upstream release or build identifier.
    pub upstream_version: String,
    /// The `.deb` download URL.
    pub url: String,
    /// Size of the `.deb` in bytes.
    pub size: u64,
    /// Lowercase hex SHA-256 of the `.deb`.
    pub sha256: String,
    /// The member path inside the archive; `usr/bin/translateLocally`.
    pub binary_path: String,
    /// Size of the extracted binary.
    pub binary_size: u64,
    /// Lowercase hex SHA-256 of the extracted binary.
    pub binary_sha256: String,
}

/// The engine catalog: platform (`linux-x86_64`) → artifact.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct EngineCatalog {
    pub version: u32,
    #[serde(default)]
    pub artifacts: BTreeMap<String, EngineArtifact>,
}

impl EngineCatalog {
    /// The catalog embedded in the application.
    pub fn bundled() -> Result<Self, BergamotModelError> {
        Self::from_toml_str(BUNDLED_ENGINE_CATALOG)
    }

    pub fn from_toml_str(input: &str) -> Result<Self, BergamotModelError> {
        let catalog: Self = toml::from_str(input)
            .map_err(|error| BergamotModelError::Registry(error.to_string()))?;
        catalog.validate()?;
        Ok(catalog)
    }

    /// The bundled catalog, or the file named by
    /// `OVERGLOT_BERGAMOT_ENGINE_REGISTRY` when it is valid.
    pub fn with_default_source() -> Self {
        if let Some(path) = std::env::var_os("OVERGLOT_BERGAMOT_ENGINE_REGISTRY")
            && let Ok(text) = fs::read_to_string(path)
            && let Ok(catalog) = Self::from_toml_str(&text)
        {
            return catalog;
        }
        Self::bundled().unwrap_or_else(|_| Self {
            version: 1,
            artifacts: BTreeMap::new(),
        })
    }

    fn validate(&self) -> Result<(), BergamotModelError> {
        if self.version != 1 {
            return Err(BergamotModelError::Registry(format!(
                "unsupported engine catalog version {}",
                self.version
            )));
        }
        for (platform, artifact) in &self.artifacts {
            if platform.trim().is_empty()
                || !platform
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
            {
                return Err(BergamotModelError::Registry(format!(
                    "invalid engine platform key `{platform}`"
                )));
            }
            let path = Path::new(&artifact.binary_path);
            if artifact.binary_path.trim().is_empty()
                || path.is_absolute()
                || path
                    .components()
                    .any(|component| !matches!(component, Component::Normal(_)))
            {
                return Err(BergamotModelError::Registry(format!(
                    "unsafe engine binary path for {platform}"
                )));
            }
            if !artifact.url.starts_with("https://") && !artifact.url.starts_with("http://") {
                return Err(BergamotModelError::Registry(format!(
                    "unsupported engine URL for {platform}"
                )));
            }
            if artifact.size == 0 || artifact.binary_size == 0 {
                return Err(BergamotModelError::Registry(format!(
                    "the engine artifact for {platform} is empty"
                )));
            }
            if artifact.binary_size > MAX_BINARY_BYTES {
                return Err(BergamotModelError::Registry(format!(
                    "the engine binary for {platform} exceeds the size bound"
                )));
            }
            for digest in [&artifact.sha256, &artifact.binary_sha256] {
                if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(BergamotModelError::Registry(format!(
                        "invalid engine SHA-256 for {platform}"
                    )));
                }
            }
            if artifact.project.trim().is_empty()
                || artifact.license.trim().is_empty()
                || artifact.upstream_version.trim().is_empty()
            {
                return Err(BergamotModelError::Registry(format!(
                    "the engine artifact for {platform} has incomplete attribution"
                )));
            }
        }
        Ok(())
    }

    pub fn artifact(&self, platform: &str) -> Option<&EngineArtifact> {
        self.artifacts.get(platform)
    }
}

/// The current platform key, matching the catalog (`linux-x86_64`).
pub fn current_platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// The directory the downloaded engine binary lives in.
pub fn engine_dir() -> PathBuf {
    default_bergamot_root().join("bin")
}

/// The default installed engine binary path.
pub fn engine_path() -> PathBuf {
    engine_dir().join(ENGINE_BINARY_NAME)
}

/// Resolves the engine the sidecar should spawn:
/// `OVERGLOT_BERGAMOT_ENGINE`, the installed path, then next to the
/// application executable.
pub fn resolve_engine() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("OVERGLOT_BERGAMOT_ENGINE") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!(
            "OVERGLOT_BERGAMOT_ENGINE points at a missing file: {}",
            path.display()
        ));
    }
    let installed = engine_path();
    if installed.is_file() {
        return Ok(installed);
    }
    if let Ok(executable) = std::env::current_exe()
        && let Some(dir) = executable.parent()
    {
        let candidate = dir.join(ENGINE_BINARY_NAME);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(format!(
        "the prebuilt bergamot engine is not installed: download it in the translation settings, \
         place {ENGINE_BINARY_NAME} at {}, or set OVERGLOT_BERGAMOT_ENGINE",
        installed.display()
    ))
}

/// Whether a resolved engine binary exists. This never executes or loads it.
pub fn engine_installed() -> bool {
    resolve_engine().is_ok_and(|path| path.is_file())
}

/// Downloads and verifies the catalogued `.deb` for the current platform,
/// extracts the pinned binary, verifies it, and installs it atomically.
pub fn install_engine(
    catalog: &EngineCatalog,
    bin_dir: &Path,
    downloader: &dyn Downloader,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<PathBuf, BergamotModelError> {
    let platform = current_platform();
    let artifact =
        catalog
            .artifact(&platform)
            .ok_or_else(|| BergamotModelError::EngineUnavailable {
                platform: platform.clone(),
            })?;
    let dest = bin_dir.join(ENGINE_BINARY_NAME);
    if binary_matches(&dest, artifact) {
        return Ok(dest);
    }
    fs::create_dir_all(bin_dir).map_err(|error| BergamotModelError::Io(error.to_string()))?;
    let archive = bin_dir.join(format!(".{ENGINE_BINARY_NAME}.{}.deb", std::process::id()));
    let result = (|| {
        download_verified(
            downloader,
            &artifact.url,
            &archive,
            "translateLocally .deb",
            artifact.size,
            &artifact.sha256.to_ascii_lowercase(),
            progress,
        )?;
        let binary = extract_deb_member(&archive, &artifact.binary_path)?;
        if binary.len() as u64 != artifact.binary_size {
            return Err(BergamotModelError::SizeMismatch {
                file: ENGINE_BINARY_NAME.into(),
                expected: artifact.binary_size,
                actual: binary.len() as u64,
            });
        }
        let actual = hex_digest(&binary);
        if actual != artifact.binary_sha256.to_ascii_lowercase() {
            return Err(BergamotModelError::ChecksumMismatch {
                file: ENGINE_BINARY_NAME.into(),
                expected: artifact.binary_sha256.clone(),
                actual,
            });
        }
        write_executable_atomic(&dest, &binary)?;
        Ok(dest.clone())
    })();
    let _ = fs::remove_file(&archive);
    result
}

fn binary_matches(path: &Path, artifact: &EngineArtifact) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    bytes.len() as u64 == artifact.binary_size
        && hex_digest(&bytes) == artifact.binary_sha256.to_ascii_lowercase()
}

fn write_executable_atomic(path: &Path, bytes: &[u8]) -> Result<(), BergamotModelError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| BergamotModelError::Io(error.to_string()))?;
    }
    let temp = path.with_file_name(format!(".{ENGINE_BINARY_NAME}.tmp.{}", std::process::id()));
    let result = (|| {
        fs::write(&temp, bytes).map_err(|error| BergamotModelError::Io(error.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temp, fs::Permissions::from_mode(0o755))
                .map_err(|error| BergamotModelError::Io(error.to_string()))?;
        }
        fs::rename(&temp, path).map_err(|error| BergamotModelError::Io(error.to_string()))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Extracts one path from a Debian package without external tools.
fn extract_deb_member(archive: &Path, member: &str) -> Result<Vec<u8>, BergamotModelError> {
    let bytes = fs::read(archive).map_err(|error| BergamotModelError::Io(error.to_string()))?;
    let data = ar_member(&bytes, "data.tar.gz").ok_or_else(|| {
        BergamotModelError::Engine("the engine archive has no data.tar.gz member".into())
    })?;
    let mut tar = tar::Archive::new(GzDecoder::new(data));
    let entries = tar
        .entries()
        .map_err(|error| BergamotModelError::Engine(format!("invalid engine archive: {error}")))?;
    for entry in entries {
        let mut entry = entry.map_err(|error| {
            BergamotModelError::Engine(format!("invalid engine archive: {error}"))
        })?;
        let path = entry
            .path()
            .map_err(|error| BergamotModelError::Engine(format!("invalid engine path: {error}")))?;
        let path = path.to_string_lossy();
        if path.trim_start_matches("./") != member {
            continue;
        }
        if entry.size() > MAX_BINARY_BYTES {
            return Err(BergamotModelError::Engine(
                "the engine binary exceeds the size bound".into(),
            ));
        }
        let mut binary = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut binary).map_err(|error| {
            BergamotModelError::Engine(format!("invalid engine binary: {error}"))
        })?;
        return Ok(binary);
    }
    Err(BergamotModelError::Engine(format!(
        "the engine archive does not contain {member}"
    )))
}

/// Reads one member from a Unix `ar` archive (the `.deb` container).
fn ar_member<'a>(bytes: &'a [u8], name: &str) -> Option<&'a [u8]> {
    if bytes.len() < 8 || &bytes[..8] != b"!<arch>\n" {
        return None;
    }
    let mut position = 8;
    while position + 60 <= bytes.len() {
        let header = &bytes[position..position + 60];
        if &header[58..60] != b"`\n" {
            return None;
        }
        let member = std::str::from_utf8(&header[..16]).ok()?.trim();
        let size = std::str::from_utf8(&header[48..58])
            .ok()?
            .trim()
            .parse::<usize>()
            .ok()?;
        let start = position + 60;
        let end = start.checked_add(size)?;
        if end > bytes.len() {
            return None;
        }
        if member.trim_end_matches('/') == name {
            return Some(&bytes[start..end]);
        }
        position = end + (size & 1);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    struct FixedDownloader(Vec<u8>);

    impl Downloader for FixedDownloader {
        fn download(
            &self,
            _url: &str,
            writer: &mut dyn Write,
            _progress: &mut dyn FnMut(u64, Option<u64>),
        ) -> Result<(), BergamotModelError> {
            writer
                .write_all(&self.0)
                .map_err(|error| BergamotModelError::Io(error.to_string()))
        }
    }

    fn append_ar(out: &mut Vec<u8>, name: &str, data: &[u8]) {
        let header = format!(
            "{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
            format!("{name}/"),
            0,
            0,
            0,
            "100644",
            data.len()
        );
        assert_eq!(header.len(), 60);
        out.extend_from_slice(header.as_bytes());
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(b'\n');
        }
    }

    fn deb_with(binary: &[u8], member: &str) -> Vec<u8> {
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            let mut header = tar::Header::new_gnu();
            header.set_path(member).unwrap();
            header.set_size(binary.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder.append(&header, binary).unwrap();
            builder.finish().unwrap();
        }
        let mut gz = Vec::new();
        {
            let mut encoder =
                flate2::write::GzEncoder::new(&mut gz, flate2::Compression::default());
            encoder.write_all(&tar_bytes).unwrap();
            encoder.finish().unwrap();
        }
        let mut deb = Vec::new();
        deb.extend_from_slice(b"!<arch>\n");
        append_ar(&mut deb, "debian-binary", b"2.0\n");
        append_ar(&mut deb, "data.tar.gz", &gz);
        deb
    }

    fn catalog_for(platform: &str, deb: &[u8], binary: &[u8]) -> EngineCatalog {
        let text = format!(
            r#"
version = 1
[artifacts.{platform}]
project = "XapaJIaMnu/translateLocally"
license = "MIT"
upstream_version = "test"
url = "https://example.test/translateLocally.deb"
size = {deb_size}
sha256 = "{deb_sha}"
binary_path = "usr/bin/translateLocally"
binary_size = {binary_size}
binary_sha256 = "{binary_sha}"
"#,
            deb_size = deb.len(),
            deb_sha = hex_digest(deb),
            binary_size = binary.len(),
            binary_sha = hex_digest(binary),
        );
        EngineCatalog::from_toml_str(&text).unwrap()
    }

    #[test]
    fn the_bundled_engine_catalog_is_valid() {
        let catalog = EngineCatalog::bundled().unwrap();
        let artifact = catalog
            .artifact(&current_platform())
            .expect("the current Linux target has a pinned engine");
        assert_eq!(artifact.project, "XapaJIaMnu/translateLocally");
        assert_eq!(artifact.license, "MIT");
        assert_eq!(artifact.binary_path, "usr/bin/translateLocally");
    }

    #[test]
    fn a_deb_extracts_and_installs_the_binary() {
        let binary = b"fake-translateLocally-binary";
        let deb = deb_with(binary, "usr/bin/translateLocally");
        let catalog = catalog_for(&current_platform(), &deb, binary);
        let dir = tempfile::tempdir().unwrap();
        let path = install_engine(
            &catalog,
            &dir.path().join("bin"),
            &FixedDownloader(deb),
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!(fs::read(&path).unwrap(), binary);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o755
            );
        }
        // A second install reuses the matching file.
        let again = install_engine(
            &catalog,
            &dir.path().join("bin"),
            &FixedDownloader(b"ignored".to_vec()),
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!(again, path);
    }

    #[test]
    fn an_archive_checksum_mismatch_installs_nothing() {
        let binary = b"fake-translateLocally-binary";
        let deb = deb_with(binary, "usr/bin/translateLocally");
        let catalog = catalog_for(&current_platform(), &deb, binary);
        let dir = tempfile::tempdir().unwrap();
        let error = install_engine(
            &catalog,
            &dir.path().join("bin"),
            &FixedDownloader(b"wrong".to_vec()),
            &mut |_, _| {},
        )
        .unwrap_err();
        assert!(
            matches!(
                error,
                BergamotModelError::ChecksumMismatch { .. }
                    | BergamotModelError::SizeMismatch { .. }
            ),
            "{error}"
        );
        assert!(!dir.path().join("bin").join(ENGINE_BINARY_NAME).exists());
    }

    #[test]
    fn a_binary_checksum_mismatch_installs_nothing() {
        let deb = deb_with(b"actual-binary!!", "usr/bin/translateLocally");
        let catalog = catalog_for(&current_platform(), &deb, b"expected-binary");
        let dir = tempfile::tempdir().unwrap();
        let error = install_engine(
            &catalog,
            &dir.path().join("bin"),
            &FixedDownloader(deb),
            &mut |_, _| {},
        )
        .unwrap_err();
        assert!(
            matches!(error, BergamotModelError::ChecksumMismatch { .. }),
            "{error}"
        );
        assert!(!dir.path().join("bin").join(ENGINE_BINARY_NAME).exists());
    }

    #[test]
    fn an_offline_engine_download_fails_cleanly() {
        struct OfflineDownloader;

        impl Downloader for OfflineDownloader {
            fn download(
                &self,
                _url: &str,
                _writer: &mut dyn Write,
                _progress: &mut dyn FnMut(u64, Option<u64>),
            ) -> Result<(), BergamotModelError> {
                Err(BergamotModelError::Offline)
            }
        }

        let binary = b"fake-translateLocally-binary";
        let deb = deb_with(binary, "usr/bin/translateLocally");
        let catalog = catalog_for(&current_platform(), &deb, binary);
        let dir = tempfile::tempdir().unwrap();
        let error = install_engine(
            &catalog,
            &dir.path().join("bin"),
            &OfflineDownloader,
            &mut |_, _| {},
        )
        .unwrap_err();
        assert_eq!(error, BergamotModelError::Offline);
        assert!(!dir.path().join("bin").join(ENGINE_BINARY_NAME).exists());
    }

    #[test]
    fn a_platform_without_an_engine_is_unavailable() {
        let binary = b"fake-translateLocally-binary";
        let deb = deb_with(binary, "usr/bin/translateLocally");
        let catalog = catalog_for("test-other", &deb, binary);
        let dir = tempfile::tempdir().unwrap();
        let error = install_engine(
            &catalog,
            &dir.path().join("bin"),
            &FixedDownloader(deb),
            &mut |_, _| {},
        )
        .unwrap_err();
        assert!(
            matches!(error, BergamotModelError::EngineUnavailable { .. }),
            "{error}"
        );
    }

    #[test]
    fn a_missing_member_is_an_actionable_engine_error() {
        let binary = b"fake-translateLocally-binary";
        let deb = deb_with(binary, "usr/bin/other");
        let catalog = catalog_for(&current_platform(), &deb, binary);
        let dir = tempfile::tempdir().unwrap();
        let error = install_engine(
            &catalog,
            &dir.path().join("bin"),
            &FixedDownloader(deb),
            &mut |_, _| {},
        )
        .unwrap_err();
        assert!(error.to_string().contains("does not contain"), "{error}");
    }

    #[test]
    fn an_invalid_engine_catalog_is_rejected() {
        let sha = "a".repeat(64);
        let bad_url = format!(
            "version = 1\n[artifacts.linux-x86_64]\nproject = \"x\"\nlicense = \"MIT\"\nupstream_version = \"1\"\nurl = \"file:///tmp/x\"\nsize = 1\nsha256 = \"{sha}\"\nbinary_path = \"usr/bin/x\"\nbinary_size = 1\nbinary_sha256 = \"{sha}\"\n"
        );
        assert!(EngineCatalog::from_toml_str(&bad_url).is_err());

        let bad_path = format!(
            "version = 1\n[artifacts.linux-x86_64]\nproject = \"x\"\nlicense = \"MIT\"\nupstream_version = \"1\"\nurl = \"https://example.test/x\"\nsize = 1\nsha256 = \"{sha}\"\nbinary_path = \"../x\"\nbinary_size = 1\nbinary_sha256 = \"{sha}\"\n"
        );
        assert!(EngineCatalog::from_toml_str(&bad_path).is_err());
    }
}
