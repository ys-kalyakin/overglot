//! End-to-end tests against a fake `translateLocally -p` and, when the
//! environment provides them, the real downloaded engine and pinned models.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use overglot_bergamot::{
    BergamotModels, BergamotRegistry, BergamotSidecar, BergamotTranslator, EngineCatalog,
    HttpDownloader, PackageStatus, SidecarConfig, install_engine,
};
use overglot_core::{Language, LanguagePair, TranslationContext, TranslationRequest, Translator};

fn fake_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_overglot-bergamot-fake"))
}

const STUB_MODEL: &[u8] = b"stub-model-bytes";

fn stub_sha() -> String {
    format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(STUB_MODEL))
}

/// Writes a registry with one single-file package per pair.
fn write_registry(root: &Path, pairs: &[&str]) -> PathBuf {
    let sha = stub_sha();
    let mut text = String::from("version = 1\n");
    for pair in pairs {
        text.push_str(&format!(
            r#"
[packages.{pair}]
id = "stub-{pair}"
[[packages.{pair}.files]]
dest = "model.bin"
url = "http://127.0.0.1:1/{pair}.bin"
sha256 = "{sha}"
size = {size}
"#,
            size = STUB_MODEL.len(),
        ));
    }
    let registry_path = root.join("registry.toml");
    fs::write(&registry_path, text).unwrap();
    registry_path
}

/// Writes the model file and its manifest under the layout translateLocally
/// scans, so the pair reads as Ready.
fn install_package(root: &Path, pair: &str) {
    let package_dir = root.join("translateLocally").join(pair);
    fs::create_dir_all(&package_dir).unwrap();
    fs::write(package_dir.join("model.bin"), STUB_MODEL).unwrap();
    fs::write(
        package_dir.join("manifest.toml"),
        format!(
            "version = 3\nid = \"stub-{pair}\"\npair = \"{pair}\"\n\n[[files]]\nname = \"model.bin\"\nsize = {}\nsha256 = \"{}\"\n",
            STUB_MODEL.len(),
            stub_sha()
        ),
    )
    .unwrap();
}

/// Writes a registry that registers `pair`, plus the package files and the
/// installed manifest, so the pair reads as Ready without any download.
fn install_stub_package(root: &Path, pair: &str) -> PathBuf {
    let registry = write_registry(root, &[pair]);
    install_package(root, pair);
    registry
}

fn client(root: &Path, extra_args: Vec<String>) -> BergamotSidecar {
    BergamotSidecar::new(SidecarConfig {
        binary: Some(fake_bin()),
        data_root: root.to_path_buf(),
        config_root: root.join("config"),
        extra_args,
    })
}

fn client_with_timeout(
    root: &Path,
    extra_args: Vec<String>,
    read_timeout: Duration,
) -> BergamotSidecar {
    BergamotSidecar::new_with_read_timeout(
        SidecarConfig {
            binary: Some(fake_bin()),
            data_root: root.to_path_buf(),
            config_root: root.join("config"),
            extra_args,
        },
        read_timeout,
    )
}

#[test]
fn the_fake_sidecar_translates_over_native_messaging() {
    let dir = tempfile::tempdir().unwrap();
    let sidecar = client(dir.path(), Vec::new());
    let translated = sidecar
        .translate("ja", "ru", "こんにちは")
        .expect("the fake engine translates");
    assert_eq!(translated, "[fake:ja->ru] こんにちは");

    // The session is kept: a second request reuses the same process and ids
    // keep advancing.
    let again = sidecar.translate("ja", "ru", "二行目").unwrap();
    assert_eq!(again, "[fake:ja->ru] 二行目");
}

#[test]
fn a_partial_frame_times_out_instead_of_hanging() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("partial-frame-marker");
    let sidecar = client_with_timeout(
        dir.path(),
        vec![
            "--partial-frame-once".into(),
            marker.to_string_lossy().into_owned(),
        ],
        Duration::from_millis(500),
    );
    let started = Instant::now();
    let error = sidecar
        .translate("ja", "ru", "こんにちは")
        .expect_err("a partial frame must not become a reply");
    assert!(
        error.to_string().contains("did not finish a reply"),
        "{error}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "the read deadline was not enforced: {:?}",
        started.elapsed()
    );
}

#[test]
fn a_request_after_a_timed_out_sidecar_starts_fresh_and_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("partial-frame-marker");
    let sidecar = client_with_timeout(
        dir.path(),
        vec![
            "--partial-frame-once".into(),
            marker.to_string_lossy().into_owned(),
        ],
        Duration::from_millis(500),
    );
    sidecar
        .translate("ja", "ru", "一行目")
        .expect_err("the first request stalls");
    let translated = sidecar
        .translate("ja", "ru", "二行目")
        .expect("a fresh sidecar starts after the timeout");
    assert_eq!(translated, "[fake:ja->ru] 二行目");
}

#[test]
fn an_engine_error_reply_is_actionable() {
    let dir = tempfile::tempdir().unwrap();
    let sidecar = client(dir.path(), vec!["--fail-pair".into(), "ja-ru".into()]);
    let error = sidecar
        .translate("ja", "ru", "こんにちは")
        .expect_err("the fake reports a pair failure");
    assert!(error.to_string().contains("ja-ru"), "{error}");
    assert!(error.to_string().contains("fake engine failed"), "{error}");
}

#[test]
fn a_crashed_sidecar_is_restarted_and_recovers() {
    let dir = tempfile::tempdir().unwrap();
    // The fake serves the first request, then exits on the next one; the
    // client restarts it and the retry succeeds transparently.
    let sidecar = client(dir.path(), vec!["--crash-after".into(), "1".into()]);

    let first = sidecar.translate("ja", "ru", "一行目").unwrap();
    assert_eq!(first, "[fake:ja->ru] 一行目");

    let second = sidecar.translate("ja", "ru", "二行目").unwrap();
    assert_eq!(second, "[fake:ja->ru] 二行目");

    let third = sidecar.translate("ja", "ru", "三行目").unwrap();
    assert_eq!(third, "[fake:ja->ru] 三行目");
}

#[test]
fn a_missing_sidecar_binary_is_actionable() {
    let dir = tempfile::tempdir().unwrap();
    let sidecar = BergamotSidecar::new(SidecarConfig {
        binary: Some(dir.path().join("missing-translateLocally")),
        data_root: dir.path().to_path_buf(),
        config_root: dir.path().join("config"),
        extra_args: Vec::new(),
    });
    let error = sidecar
        .translate("ja", "ru", "こんにちは")
        .expect_err("a missing binary cannot translate");
    assert!(error.to_string().contains("translateLocally"), "{error}");
    assert!(
        error.to_string().contains("OVERGLOT_BERGAMOT_ENGINE"),
        "{error}"
    );
}

#[test]
fn the_packaged_stub_model_passes_verification() {
    let dir = tempfile::tempdir().unwrap();
    install_stub_package(dir.path(), "ja-ru");
    let text = fs::read_to_string(dir.path().join("registry.toml")).unwrap();
    let registry = BergamotRegistry::from_toml_str(&text).unwrap();
    let models = BergamotModels::new(dir.path(), registry);
    assert_eq!(models.status("ja-ru"), PackageStatus::Ready);
    assert_eq!(models.package_id("ja-ru").as_deref(), Some("stub-ja-ru"));
}

#[test]
#[ignore = "downloads the pinned packages from Mozilla Remote Settings"]
fn the_pinned_catalog_packages_download_and_verify() {
    let temp = tempfile::tempdir().unwrap();
    let root = std::env::var_os("OVERGLOT_BERGAMOT_TEST_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| temp.path().to_path_buf());
    let models = BergamotModels::new(root.clone(), BergamotRegistry::bundled().unwrap());
    let downloader = overglot_bergamot::HttpDownloader::new();
    for pair in ["ja-en", "en-ru"] {
        models
            .install(pair, &downloader, true)
            .unwrap_or_else(|error| panic!("{pair}: {error}"));
        assert_eq!(models.status(pair), PackageStatus::Ready, "{pair}");
    }
    eprintln!("installed the pinned packages into {}", root.display());
}

#[test]
#[ignore = "downloads the pinned translateLocally .deb"]
fn the_pinned_engine_downloads_extracts_and_installs() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = EngineCatalog::bundled().unwrap();
    let path = install_engine(
        &catalog,
        &dir.path().join("bin"),
        &HttpDownloader::new(),
        &mut |_, _| {},
    )
    .expect("the pinned engine installs");
    assert!(path.is_file(), "{}", path.display());
    assert!(
        fs::metadata(&path).unwrap().len() > 1_000_000,
        "the extracted binary is not a stub"
    );
    eprintln!("installed the pinned engine at {}", path.display());
}

#[test]
#[ignore = "needs OVERGLOT_BERGAMOT_ENGINE and installed pinned models"]
fn the_real_engine_translates_the_pinned_models() {
    let engine = std::env::var_os("OVERGLOT_BERGAMOT_ENGINE")
        .map(PathBuf::from)
        .expect("set OVERGLOT_BERGAMOT_ENGINE to the downloaded translateLocally binary");
    let root = std::env::var_os("OVERGLOT_BERGAMOT_TEST_ROOT")
        .map(PathBuf::from)
        .expect("set OVERGLOT_BERGAMOT_TEST_ROOT to the installed model root");
    let models = BergamotModels::new(root.clone(), BergamotRegistry::bundled().unwrap());
    for pair in ["ja-en", "en-ru"] {
        assert_eq!(
            models.status(pair),
            PackageStatus::Ready,
            "{pair} must be installed"
        );
    }
    let sidecar = BergamotSidecar::new(SidecarConfig {
        binary: Some(engine),
        data_root: root.clone(),
        config_root: root.join("config"),
        extra_args: Vec::new(),
    });
    let translated = sidecar
        .translate("ja", "ru", "こんにちは")
        .expect("the real engine translates");
    assert!(!translated.trim().is_empty(), "{translated}");
    eprintln!("real engine output: {translated}");
}

fn fake_args(extra: &[&str]) -> Vec<String> {
    let mut args = vec!["--version".to_owned(), "1".to_owned()];
    args.extend(extra.iter().map(|argument| (*argument).to_owned()));
    args
}

/// Builds a translator over the registry and installs the listed packages.
fn translator_with(
    root: &Path,
    registry: &Path,
    installed: &[&str],
    extra_args: Vec<String>,
) -> BergamotTranslator {
    for pair in installed {
        install_package(root, pair);
    }
    let text = fs::read_to_string(registry).unwrap();
    let models = BergamotModels::new(root, BergamotRegistry::from_toml_str(&text).unwrap());
    BergamotTranslator::new(models, client(root, extra_args))
}

fn request(text: &str, target: &str) -> TranslationRequest {
    TranslationRequest::new(
        text,
        TranslationContext::new(vec![], "", target).unwrap(),
        1,
    )
    .unwrap()
}

fn run<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(future)
}

#[test]
fn a_pivot_pair_is_delegated_to_the_engine_as_one_request() {
    let dir = tempfile::tempdir().unwrap();
    let registry = write_registry(dir.path(), &["ja-en", "en-ru"]);
    let translator = translator_with(dir.path(), &registry, &["ja-en", "en-ru"], fake_args(&[]));
    let translated =
        run(translator.translate(&request("こんにちは", "ru"))).expect("the pivot translates");
    assert_eq!(
        translated, "[fake:ja->ru] こんにちは",
        "the engine receives one ja->ru request and pivots internally"
    );
}

#[test]
fn a_missing_pivot_leg_is_named_in_the_error() {
    let dir = tempfile::tempdir().unwrap();
    let registry = write_registry(dir.path(), &["ja-en", "en-ru"]);
    let translator = translator_with(dir.path(), &registry, &["ja-en"], fake_args(&[]));
    let error = run(translator.translate(&request("こんにちは", "ru")))
        .expect_err("the en-ru leg is missing");
    assert!(error.to_string().contains("en-ru"), "{error}");
    assert!(error.to_string().contains("not installed"), "{error}");
}

#[test]
fn an_engine_failure_fails_the_line() {
    let dir = tempfile::tempdir().unwrap();
    let registry = write_registry(dir.path(), &["ja-en", "en-ru"]);
    let translator = translator_with(
        dir.path(),
        &registry,
        &["ja-en", "en-ru"],
        fake_args(&["--fail-pair", "ja-ru"]),
    );
    let error = run(translator.translate(&request("こんにちは", "ru")))
        .expect_err("the engine reports a failure");
    assert!(error.to_string().contains("ja-ru"), "{error}");
    assert!(error.to_string().contains("fake engine failed"), "{error}");
}

#[test]
fn the_direct_package_wins_over_a_pivot() {
    let dir = tempfile::tempdir().unwrap();
    let registry = write_registry(dir.path(), &["ja-ru", "ja-en", "en-ru"]);
    let translator = translator_with(
        dir.path(),
        &registry,
        &["ja-ru", "ja-en", "en-ru"],
        fake_args(&[]),
    );
    let translated =
        run(translator.translate(&request("こんにちは", "ru"))).expect("the direct package serves");
    assert_eq!(translated, "[fake:ja->ru] こんにちは");
}

#[test]
fn an_unpublished_pair_is_an_actionable_error() {
    let dir = tempfile::tempdir().unwrap();
    let registry = write_registry(dir.path(), &["ja-en", "en-ru"]);
    let translator = translator_with(dir.path(), &registry, &[], fake_args(&[]));
    let error = run(translator.translate(&request("こんにちは", "de")))
        .expect_err("ja-de has no package or pivot");
    assert!(error.to_string().contains("ja-de"), "{error}");
    assert!(error.to_string().contains("no bergamot"), "{error}");
}

#[test]
fn support_follows_the_plan_not_the_install_state() {
    let dir = tempfile::tempdir().unwrap();
    let registry = write_registry(dir.path(), &["ja-en", "en-ru"]);
    let translator = translator_with(dir.path(), &registry, &[], fake_args(&[]));
    assert!(translator.supports(LanguagePair {
        source: Language::Ja,
        target: "ru",
    }));
    assert!(!translator.supports(LanguagePair {
        source: Language::Ja,
        target: "de",
    }));
}
