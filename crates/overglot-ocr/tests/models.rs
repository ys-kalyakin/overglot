use std::{collections::HashMap, fs, io::Write, path::PathBuf};

use overglot_ocr::models::{
    Downloader, ModelError, ModelManager, ModelManifest, ModelStatus, default_models_root,
};
use sha2::{Digest, Sha256};

#[derive(Default)]
struct FakeDownloader {
    payloads: HashMap<String, Vec<u8>>,
    mode: FakeMode,
    calls: std::sync::atomic::AtomicUsize,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum FakeMode {
    #[default]
    Ok,
    Offline,
    InterruptedAfter(usize),
    WrongPayload,
}

impl Downloader for FakeDownloader {
    fn download(
        &self,
        url: &str,
        writer: &mut dyn Write,
        _progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<(), ModelError> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        match self.mode {
            FakeMode::Offline => return Err(ModelError::Offline),
            FakeMode::WrongPayload => {
                writer.write_all(b"wrong").unwrap();
                return Ok(());
            }
            FakeMode::InterruptedAfter(limit) => {
                let payload = self.payloads.get(url).cloned().unwrap_or_default();
                let take = limit.min(payload.len());
                writer.write_all(&payload[..take]).unwrap();
                return Err(ModelError::Download("connection interrupted".into()));
            }
            FakeMode::Ok => {}
        }
        let payload = self
            .payloads
            .get(url)
            .unwrap_or_else(|| panic!("no fake payload for {url}"));
        writer.write_all(payload).unwrap();
        Ok(())
    }
}

fn hex(payload: &[u8]) -> String {
    format!("{:x}", Sha256::digest(payload))
}

fn tiny_manifest(payloads: &HashMap<String, Vec<u8>>) -> ModelManifest {
    let mut files = Vec::new();
    for dest in [
        "small_det/inference.onnx",
        "small_det/inference.yml",
        "small_rec/inference.onnx",
        "small_rec/inference.yml",
    ] {
        let url = format!("https://example.test/{dest}");
        let payload = payloads.get(&url).expect("payload");
        files.push(overglot_ocr::models::ModelFile {
            dest: dest.into(),
            url,
            sha256: hex(payload),
            size: payload.len() as u64,
        });
    }
    ModelManifest {
        version: 1,
        engine: "test-engine".into(),
        files,
    }
}

fn tiny_payloads() -> HashMap<String, Vec<u8>> {
    let mut payloads = HashMap::new();
    for (index, dest) in [
        "small_det/inference.onnx",
        "small_det/inference.yml",
        "small_rec/inference.onnx",
        "small_rec/inference.yml",
    ]
    .into_iter()
    .enumerate()
    {
        payloads.insert(
            format!("https://example.test/{dest}"),
            format!("payload-number-{index}-{}", "x".repeat(64)).into_bytes(),
        );
    }
    payloads
}

fn manager(
    dir: &tempfile::TempDir,
    payloads: &HashMap<String, Vec<u8>>,
) -> (ModelManager, PathBuf) {
    let root = dir.path().join("models");
    let manager = ModelManager::new(&root, tiny_manifest(payloads));
    (manager, root)
}

#[test]
fn downloads_verifies_and_reports_ready() {
    let dir = tempfile::tempdir().unwrap();
    let payloads = tiny_payloads();
    let (manager, root) = manager(&dir, &payloads);
    let downloader = FakeDownloader {
        payloads: payloads.clone(),
        ..Default::default()
    };

    assert_eq!(manager.status(), ModelStatus::Missing);
    manager.install(&downloader, true).unwrap();
    assert_eq!(manager.status(), ModelStatus::Ready);
    manager.verify().unwrap();

    let paths = manager.paths().expect("paths");
    assert_eq!(
        fs::read(paths.det_dir.join("inference.onnx")).unwrap(),
        payloads["https://example.test/small_det/inference.onnx"]
    );
    assert_eq!(
        fs::read(paths.rec_dir.join("inference.yml")).unwrap(),
        payloads["https://example.test/small_rec/inference.yml"]
    );
    assert!(root.join("test-engine/small_rec/inference.onnx").exists());

    // A second install with a downloader that must not be called.
    let blocked = FakeDownloader {
        mode: FakeMode::Offline,
        ..Default::default()
    };
    manager.install(&blocked, false).unwrap();
}

#[test]
fn checksum_mismatch_rejects_the_file_and_leaves_no_destination() {
    let dir = tempfile::tempdir().unwrap();
    let payloads = tiny_payloads();
    let (manager, _) = manager(&dir, &payloads);
    let downloader = FakeDownloader {
        payloads,
        mode: FakeMode::WrongPayload,
        ..Default::default()
    };

    let error = manager.install(&downloader, true).unwrap_err();
    assert!(matches!(
        error,
        ModelError::SizeMismatch { .. } | ModelError::ChecksumMismatch { .. }
    ));
    assert!(
        !manager
            .paths()
            .is_some_and(|paths| paths.det_dir.join("inference.onnx").exists())
    );
    assert_eq!(manager.status(), ModelStatus::Missing);
}

#[test]
fn interrupted_download_removes_temp_files_and_keeps_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let payloads = tiny_payloads();
    let (manager, _) = manager(&dir, &payloads);

    // Install one valid file first by using a one-file manifest? Simpler:
    // install everything successfully, then force a corrupt repair attempt.
    let good = FakeDownloader {
        payloads: payloads.clone(),
        ..Default::default()
    };
    manager.install(&good, true).unwrap();
    let paths = manager.paths().unwrap();
    let existing = fs::read(paths.det_dir.join("inference.onnx")).unwrap();

    // Corrupt one file, then interrupt the repair.
    fs::write(paths.det_dir.join("inference.onnx"), b"corrupt").unwrap();
    let interrupted = FakeDownloader {
        payloads,
        mode: FakeMode::InterruptedAfter(3),
        ..Default::default()
    };
    let error = manager.install(&interrupted, true).unwrap_err();
    assert!(matches!(error, ModelError::Download(_)));
    // The corrupt file is still there, not replaced by a partial file.
    assert_eq!(
        fs::read(paths.det_dir.join("inference.onnx")).unwrap(),
        b"corrupt"
    );
    // No temp files remain.
    let entries: Vec<_> = fs::read_dir(&paths.det_dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries.len(), 2, "unexpected files: {entries:?}");
    assert!(!existing.is_empty());
}

#[test]
fn missing_models_offline_is_actionable() {
    let dir = tempfile::tempdir().unwrap();
    let payloads = tiny_payloads();
    let (manager, _) = manager(&dir, &payloads);

    let error = manager
        .install(&FakeDownloader::default(), false)
        .unwrap_err();
    match error {
        ModelError::MissingModels { missing } => assert_eq!(missing.len(), 4),
        other => panic!("unexpected error: {other}"),
    }

    let error = manager
        .install(
            &FakeDownloader {
                mode: FakeMode::Offline,
                ..Default::default()
            },
            true,
        )
        .unwrap_err();
    assert_eq!(error, ModelError::Offline);
}

#[test]
fn bundled_models_are_copied_without_download() {
    let dir = tempfile::tempdir().unwrap();
    let payloads = tiny_payloads();
    let bundled = dir.path().join("bundled");
    for (url, payload) in &payloads {
        let dest = url.strip_prefix("https://example.test/").unwrap();
        let path = bundled.join(dest);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, payload).unwrap();
    }

    let root = dir.path().join("models");
    let manager = ModelManager::new(&root, tiny_manifest(&payloads)).with_bundled_root(&bundled);
    let blocked = FakeDownloader {
        mode: FakeMode::Offline,
        ..Default::default()
    };
    manager.install(&blocked, false).unwrap();
    manager.verify().unwrap();
    assert!(
        manager
            .paths()
            .unwrap()
            .det_dir
            .join("inference.onnx")
            .exists()
    );
}

#[test]
fn manifest_rejects_invalid_destinations_and_hashes() {
    let base = r#"
version = 1
engine = "ppocrv6"
[[files]]
dest = "small_det/inference.onnx"
url = "https://example.test/det"
sha256 = "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e"
size = 10
"#;
    assert!(ModelManifest::from_toml_str(base).is_ok());
    assert!(
        ModelManifest::from_toml_str(&base.replace("small_det/inference.onnx", "../evil")).is_err()
    );
    assert!(
        ModelManifest::from_toml_str(&base.replace(
            "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e",
            "not-a-hash"
        ))
        .is_err()
    );
    assert!(ModelManifest::from_toml_str(&base.replace("version = 1", "version = 2")).is_err());
}

#[test]
fn bundled_manifest_is_valid_and_has_the_expected_files() {
    let manifest = ModelManifest::bundled().expect("bundled manifest");
    assert_eq!(manifest.engine, "ppocrv6");
    assert_eq!(manifest.files.len(), 4);
    assert_eq!(manifest.version, 1);
}

#[test]
fn local_models_match_the_bundled_manifest_when_present() {
    let root = default_models_root();
    let manager = ModelManager::new(root, ModelManifest::bundled().unwrap());
    if manager.status() == ModelStatus::Missing {
        eprintln!("local PP-OCRv6 models are absent; skipping checksum verification");
        return;
    }
    manager
        .verify()
        .expect("local models must match the manifest");
}

#[test]
fn remove_frees_models_and_disables_ocr_until_reinstall() {
    let dir = tempfile::tempdir().unwrap();
    let payloads = tiny_payloads();
    let (manager, _) = manager(&dir, &payloads);
    let good = FakeDownloader {
        payloads: payloads.clone(),
        ..Default::default()
    };
    manager.install(&good, true).unwrap();
    assert_eq!(manager.status(), ModelStatus::Ready);

    manager.remove().unwrap();
    assert_eq!(manager.status(), ModelStatus::Missing);
    assert!(manager.paths().is_none());
    assert!(matches!(
        manager.verify(),
        Err(ModelError::MissingModels { .. })
    ));

    manager.install(&good, true).unwrap();
    assert_eq!(manager.status(), ModelStatus::Ready);
    manager.verify().unwrap();
}

#[test]
fn a_same_size_change_is_a_checksum_error() {
    let dir = tempfile::tempdir().unwrap();
    let payloads = tiny_payloads();
    let (manager, _) = manager(&dir, &payloads);
    let good = FakeDownloader {
        payloads,
        ..Default::default()
    };
    manager.install(&good, true).unwrap();
    let paths = manager.paths().unwrap();
    let path = paths.det_dir.join("inference.onnx");
    let mut bytes = fs::read(&path).unwrap();
    bytes[0] ^= 0xff;
    fs::write(&path, &bytes).unwrap();

    assert_eq!(manager.status(), ModelStatus::Ready);
    assert!(manager.paths().is_some());
    match manager.verify() {
        Err(ModelError::ChecksumMismatch { file, .. }) => {
            assert_eq!(file, "small_det/inference.onnx");
        }
        other => panic!("expected a checksum error, got {other:?}"),
    }
}

#[test]
fn repair_replaces_corrupt_models() {
    let dir = tempfile::tempdir().unwrap();
    let payloads = tiny_payloads();
    let (manager, _) = manager(&dir, &payloads);
    let good = FakeDownloader {
        payloads: payloads.clone(),
        ..Default::default()
    };
    manager.install(&good, true).unwrap();
    let paths = manager.paths().unwrap();
    fs::write(paths.det_dir.join("inference.onnx"), b"corrupt").unwrap();
    assert_eq!(
        manager.status(),
        ModelStatus::Corrupt {
            file: "small_det/inference.onnx".into()
        }
    );
    assert!(manager.verify().is_err());

    manager.install(&good, true).unwrap();
    assert_eq!(manager.status(), ModelStatus::Ready);
    manager.verify().unwrap();
    assert_eq!(
        fs::read(paths.det_dir.join("inference.onnx")).unwrap(),
        payloads["https://example.test/small_det/inference.onnx"]
    );
}
