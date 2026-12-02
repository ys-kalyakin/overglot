use std::fs;

use overglot_core::{
    AdvanceMode, Cutout, EngineKind, OverlayPlacement, PlaceholderMode, Region, SourceLanguage,
    TextAlign, TextRevealMode, TranslationStyle,
};
use overglot_settings::{
    CaptureBackendKind, Config, GIGACHAT_DEFAULT_MODEL, GIGACHAT_MODELS, OcrEngineKind,
    OverlayBackendKind, ProviderPreset, UiLanguage,
};

#[test]
fn defaults_match_the_design() {
    let config = Config::default();
    assert_eq!(config.version, 2);
    assert_eq!(config.active_profile, "default");
    assert_eq!(config.general.source_language, SourceLanguage::Auto);
    assert_eq!(config.general.target_language, "ru");
    assert_eq!(config.general.translation_style, TranslationStyle::Neutral);
    assert_eq!(config.capture.backend, CaptureBackendKind::Auto);
    assert_eq!(config.capture.fps, 4);
    assert_eq!(config.capture.output, None);
    assert_eq!(config.region, Region::default());
    assert!(config.pipeline.filter_patterns.is_empty());
    assert_eq!(config.ocr.engine, OcrEngineKind::PpocrV6);
    assert_eq!(config.ocr.confidence, 0.5);
    assert_eq!(config.ocr.min_chars, 2);
    assert_eq!(config.ocr.threads, 2);
    assert_eq!(config.ocr.det_limit_side_len, 960);
    assert_eq!(config.pipeline.settle_ms, 500);
    assert_eq!(config.pipeline.growth_settle_ms, 1000);
    assert_eq!(config.pipeline.similarity, 0.85);
    assert_eq!(config.pipeline.linger_ms, 2500);
    assert_eq!(config.pipeline.min_text_chars, 15);
    assert_eq!(config.pipeline.idle_enter_threshold, 0.01);
    assert_eq!(config.pipeline.idle_unlock_threshold, 0.02);
    assert_eq!(config.pipeline.idle_text_similarity, 0.95);
    assert_eq!(config.pipeline.idle_passes, 3);
    assert_eq!(config.pipeline.idle_min_ms, 250);
    assert_eq!(config.pipeline.idle_sample_ms, 1500);
    assert_eq!(config.pipeline.idle_deep_sample_ms, 6000);
    assert_eq!(config.pipeline.idle_burst_samples, 8);
    assert_eq!(config.dialogue.advance_mode, AdvanceMode::Auto);
    assert_eq!(config.dialogue.text_reveal, TextRevealMode::Typewriter);
    assert!(config.dialogue.static_content_idle);
    assert_eq!(config.dialogue.min_visible_ms, 1000);
    assert_eq!(config.dialogue.max_pending_lines, 12);
    assert_eq!(config.overlay.backend, OverlayBackendKind::Auto);
    assert_eq!(config.overlay.position.placement, OverlayPlacement::Below);
    assert_eq!(config.overlay.style.font_family, None);
    assert_eq!(config.overlay.style.text_align, TextAlign::Left);
    assert_eq!(config.overlay.style.history_slots, 2);
    assert_eq!(config.overlay.style.slot_lines, 2);
    assert_eq!(config.overlay.style.previous_alpha, 0.5);
    assert_eq!(config.overlay.style.placeholder, PlaceholderMode::Source);
    assert_eq!(config.translation.max_in_flight, 3);
    assert_eq!(config.translation.openai.preset, ProviderPreset::DeepSeek);
    assert_eq!(
        config.translation.openai.base_url,
        "https://api.deepseek.com"
    );
    assert_eq!(config.translation.openai.model, "deepseek-flash");
    assert_eq!(config.translation.openai.context_lines, 3);
    assert_eq!(config.translation.openai.timeout_ms, 5000);
    assert!(config.translation.openai.stream);
    assert!(config.translation.openai.api_key_required);
    assert_eq!(config.translation.openai.extra_body, None);
    assert_eq!(config.translation.openai.api_key, None);
    assert_eq!(config.translation.gigachat.model, "GigaChat-2-Max");
    assert_eq!(config.translation.gigachat.auth_key, None);
    assert_eq!(config.ui.language, UiLanguage::System);
}

#[test]
fn invalid_detector_limit_falls_back_with_a_warning() {
    let (config, warnings) = Config::parse_str("[ocr]\ndet_limit_side_len = 200\n").unwrap();
    assert_eq!(config.ocr.det_limit_side_len, 960);
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("ocr.det_limit_side_len")),
        "{warnings:?}"
    );
}

#[test]
fn gigachat_settings_persist_and_keep_the_model_in_the_cache_identity() {
    let (mut config, warnings) = Config::parse_str(
        "[translation]\nengines = [\"gigachat\"]\n\n[translation.gigachat]\nmodel = \"GigaChat-3-Lightning\"\nauth_key = \"test-key\"\n",
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config.translation.gigachat.model, "GigaChat-3-Lightning");
    assert!(config.primary_engine_ready());
    assert_eq!(
        config
            .translation
            .engine_identity(EngineKind::GigaChat, "ja", "ru", None),
        "gigachat"
    );
    assert_eq!(
        config.translation.engine_model(EngineKind::GigaChat, None),
        "GigaChat-3-Lightning"
    );

    config.translation.gigachat.model = "GigaChat-2-Max".into();
    assert_eq!(
        config.translation.engine_model(EngineKind::GigaChat, None),
        "GigaChat-2-Max"
    );
    config.translation.gigachat.auth_key = None;
    assert!(!config.primary_engine_ready());
}

#[test]
fn gigachat_and_openai_coexist_without_overwriting_each_other() {
    let (config, warnings) = Config::parse_str(
        "[translation]\nengines = [\"openai\", \"gigachat\"]\n\n[translation.gigachat]\nmodel = \"GigaChat-2-Pro\"\nauth_key = \"giga-key\"\n",
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        config.translation.engines,
        vec![EngineKind::OpenAi, EngineKind::GigaChat]
    );
    assert_eq!(
        config.translation.openai.base_url,
        "https://api.deepseek.com"
    );
    assert_eq!(config.translation.openai.model, "deepseek-flash");
    assert_eq!(config.translation.gigachat.model, "GigaChat-2-Pro");
    assert_eq!(
        config
            .translation
            .engine_identity(EngineKind::OpenAi, "ja", "ru", None),
        "deepseek"
    );
    assert_eq!(
        config
            .translation
            .engine_identity(EngineKind::GigaChat, "ja", "ru", None),
        "gigachat"
    );
}

#[test]
fn gigachat_model_catalog_keeps_the_default_and_six_known_models() {
    assert_eq!(GIGACHAT_DEFAULT_MODEL, "GigaChat-2-Max");
    assert_eq!(GIGACHAT_MODELS.len(), 6);
    assert!(GIGACHAT_MODELS.contains(&GIGACHAT_DEFAULT_MODEL));
    assert!(GIGACHAT_MODELS.contains(&"GigaChat-3-Lightning"));
}

#[test]
fn interface_language_is_optional_and_uses_system_by_default() {
    let (config, warnings) = Config::parse_str("[capture]\nfps = 6\n").unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config.ui.language, UiLanguage::System);

    for (token, expected) in [
        ("system", UiLanguage::System),
        ("ru", UiLanguage::Russian),
        ("en", UiLanguage::English),
    ] {
        let (config, warnings) =
            Config::parse_str(&format!("[ui]\nlanguage = \"{token}\"\n")).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(config.ui.language, expected);
    }
}

#[test]
fn interface_language_round_trips_through_toml() {
    for language in UiLanguage::ALL {
        let mut config = Config::default();
        config.ui.language = language;
        let text = config.to_toml_string().unwrap();
        assert!(text.contains("[ui]"), "{text}");
        assert!(text.contains(&format!("language = \"{}\"", language.as_str())));
        let (parsed, warnings) = Config::parse_str(&text).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(parsed.ui.language, language);
    }
}

#[test]
fn invalid_interface_language_warns_and_falls_back_to_system() {
    let (config, warnings) = Config::parse_str("[ui]\nlanguage = \"de\"\n").unwrap();
    assert_eq!(config.ui.language, UiLanguage::System);
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("ui.language")),
        "{warnings:?}"
    );
}

#[test]
fn partial_config_keeps_defaults() {
    let (config, warnings) = Config::parse_str(
        r#"
[capture]
fps = 6
output = "DP-1"
"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config.capture.fps, 6);
    assert_eq!(config.capture.output.as_deref(), Some("DP-1"));
    assert_eq!(config.capture.backend, CaptureBackendKind::Auto);
    assert_eq!(config.ocr.threads, 2);
    assert_eq!(config.general.target_language, "ru");
    assert_eq!(config.pipeline.min_text_chars, 15);
}

#[test]
fn invalid_values_fall_back_and_produce_warnings() {
    let (config, warnings) = Config::parse_str(
        r##"
version = 1

[general]
source_language = "fr"
target_language = "  "

[region]
x = 2.0
y = 0.1
w = 0.5
h = 0.2

[capture]
backend = "nonsense"
fps = 99
output = "  "

[ocr]
engine = "tesseract"
confidence = 2.0
min_chars = 0
threads = 0

[pipeline]
settle_ms = 999999
similarity = 2.0
linger_ms = 999999
min_text_chars = 101
idle_enter_threshold = 2.0
idle_unlock_threshold = 0.001
idle_text_similarity = 1.5
idle_passes = 0
idle_min_ms = 999999
idle_sample_ms = 50
idle_deep_sample_ms = 100
idle_burst_samples = 0

[dialogue]
advance_mode = "sometimes"
min_visible_ms = 999999
max_pending_lines = 0

[overlay]
backend = "nonsense"
placement = "sideways"
gap_px = -1
font_size = 0.0
max_width_px = 0
max_lines = 0
history_slots = 9
slot_lines = 0
previous_alpha = 2.0
placeholder = "blink"
padding = -1.0
corner_radius = -1.0
text_color = "#XYZ"
background = "#00000000"

[translation]
max_in_flight = 99

[translation.deepseek]
model = "  "
context_lines = 99
min_context_chars = 99999
timeout_ms = 1
"##,
    )
    .unwrap();

    let defaults = Config::default();
    assert_eq!(
        config.general.source_language,
        defaults.general.source_language
    );
    assert_eq!(config.general.target_language, "ru");
    assert_eq!(config.region, defaults.region);
    assert_eq!(config.capture.backend, defaults.capture.backend);
    assert_eq!(config.capture.fps, 4);
    assert_eq!(config.capture.output, None);
    assert_eq!(config.ocr.engine, defaults.ocr.engine);
    assert_eq!(config.ocr.confidence, 0.5);
    assert_eq!(config.ocr.min_chars, 2);
    assert_eq!(config.ocr.threads, 2);
    assert_eq!(config.pipeline.settle_ms, 500);
    assert_eq!(config.pipeline.growth_settle_ms, 1000);
    assert_eq!(config.pipeline.similarity, 0.85);
    assert_eq!(config.pipeline.linger_ms, 2500);
    assert_eq!(config.pipeline.min_text_chars, 15);
    assert_eq!(config.pipeline.idle_enter_threshold, 0.01);
    assert_eq!(config.pipeline.idle_unlock_threshold, 0.02);
    assert_eq!(config.pipeline.idle_text_similarity, 0.95);
    assert_eq!(config.pipeline.idle_passes, 3);
    assert_eq!(config.pipeline.idle_min_ms, 250);
    assert_eq!(config.pipeline.idle_sample_ms, 1500);
    assert_eq!(config.pipeline.idle_deep_sample_ms, 6000);
    assert_eq!(config.pipeline.idle_burst_samples, 8);
    assert_eq!(config.dialogue.advance_mode, AdvanceMode::Auto);
    assert_eq!(config.dialogue.min_visible_ms, 1000);
    assert_eq!(config.dialogue.max_pending_lines, 12);
    assert_eq!(config.overlay.backend, defaults.overlay.backend);
    assert_eq!(
        config.overlay.position.placement,
        defaults.overlay.position.placement
    );
    assert_eq!(config.overlay.position.gap_px, 24);
    assert_eq!(config.overlay.style.font_size, 28.0);
    assert_eq!(config.overlay.style.max_width_px, 900);
    assert_eq!(config.overlay.style.history_slots, 2);
    assert_eq!(config.overlay.style.slot_lines, 2);
    assert_eq!(config.overlay.style.previous_alpha, 0.5);
    assert_eq!(config.overlay.style.placeholder, PlaceholderMode::Source);
    assert_eq!(config.overlay.style.padding, 12.0);
    assert_eq!(config.overlay.style.corner_radius, 8.0);
    assert_eq!(
        config.overlay.style.text_color,
        defaults.overlay.style.text_color
    );
    assert_eq!(config.translation.max_in_flight, 3);
    assert_eq!(config.translation.openai.model, "deepseek-flash");
    assert_eq!(config.translation.openai.context_lines, 3);
    assert_eq!(config.translation.openai.min_context_chars, 20);
    assert_eq!(config.translation.openai.timeout_ms, 5000);

    for field in [
        "source_language",
        "target_language",
        "region",
        "capture.backend",
        "capture.fps",
        "ocr.engine",
        "ocr.confidence",
        "ocr.min_chars",
        "ocr.threads",
        "pipeline.settle_ms",
        "pipeline.similarity",
        "pipeline.linger_ms",
        "pipeline.min_text_chars",
        "pipeline.idle_enter_threshold",
        "pipeline.idle_unlock_threshold",
        "pipeline.idle_text_similarity",
        "pipeline.idle_passes",
        "pipeline.idle_min_ms",
        "pipeline.idle_sample_ms",
        "pipeline.idle_deep_sample_ms",
        "pipeline.idle_burst_samples",
        "dialogue.advance_mode",
        "dialogue.min_visible_ms",
        "dialogue.max_pending_lines",
        "overlay.backend",
        "overlay.placement",
        "overlay.gap_px",
        "overlay.font_size",
        "overlay.max_width_px",
        "overlay.history_slots",
        "overlay.slot_lines",
        "overlay.previous_alpha",
        "overlay.placeholder",
        "overlay.max_lines",
        "overlay.padding",
        "overlay.corner_radius",
        "overlay.text_color",
        "translation.max_in_flight",
        "translation.deepseek.model",
        "translation.deepseek.context_lines",
        "translation.deepseek.min_context_chars",
        "translation.deepseek.timeout_ms",
    ] {
        assert!(
            warnings.iter().any(|w| w.contains(field)),
            "missing warning for {field}: {warnings:?}"
        );
    }
}

#[test]
fn conflicting_idle_pairs_fall_back_to_defaults() {
    let (config, warnings) = Config::parse_str(
        r#"
[pipeline]
idle_enter_threshold = 0.5
idle_unlock_threshold = 0.01
idle_sample_ms = 2000
idle_deep_sample_ms = 600
"#,
    )
    .unwrap();
    assert_eq!(config.pipeline.idle_enter_threshold, 0.01);
    assert_eq!(config.pipeline.idle_unlock_threshold, 0.02);
    assert_eq!(config.pipeline.idle_sample_ms, 1500);
    assert_eq!(config.pipeline.idle_deep_sample_ms, 6000);
    for field in [
        "pipeline.idle_unlock_threshold",
        "pipeline.idle_deep_sample_ms",
    ] {
        assert!(
            warnings.iter().any(|w| w.contains(field)),
            "missing warning for {field}: {warnings:?}"
        );
    }
}

#[test]
fn translation_style_parses_and_falls_back_to_neutral() {
    let (config, warnings) = Config::parse_str(
        r#"
[general]
translation_style = "gangster"
"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config.general.translation_style, TranslationStyle::Gangster);

    let (missing, warnings) = Config::parse_str("[capture]\nfps = 5\n").unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(missing.general.translation_style, TranslationStyle::Neutral);

    let (invalid, warnings) = Config::parse_str(
        r#"
[general]
translation_style = "pirate"
"#,
    )
    .unwrap();
    assert_eq!(invalid.general.translation_style, TranslationStyle::Neutral);
    assert!(
        warnings.iter().any(|w| w.contains("translation_style")),
        "{warnings:?}"
    );
}

#[test]
fn text_reveal_mode_parses_and_falls_back() {
    let (config, warnings) = Config::parse_str("[dialogue]\ntext_reveal = \"instant\"\n").unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config.dialogue.text_reveal, TextRevealMode::Instant);

    let (missing, warnings) = Config::parse_str("[capture]\nfps = 5\n").unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(missing.dialogue.text_reveal, TextRevealMode::Typewriter);

    let (invalid, warnings) =
        Config::parse_str("[dialogue]\ntext_reveal = \"sometimes\"\n").unwrap();
    assert_eq!(invalid.dialogue.text_reveal, TextRevealMode::Typewriter);
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("dialogue.text_reveal")),
        "{warnings:?}"
    );
}

#[test]
fn malformed_toml_uses_defaults_and_preserves_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let broken = "version = 1\n[capture\nfps = 4\n";
    fs::write(&path, broken).unwrap();

    let loaded = Config::load(&path);
    assert_eq!(loaded.config, Config::default());
    assert!(!loaded.warnings.is_empty());
    assert_eq!(fs::read_to_string(&path).unwrap(), broken);
}

#[test]
fn unsupported_version_uses_defaults() {
    let (config, warnings) = Config::parse_str("version = 99\n[capture]\nfps = 6\n").unwrap();
    assert_eq!(config, Config::default());
    assert!(warnings.iter().any(|w| w.contains("version")));
}

#[test]
fn empty_optional_values_become_none() {
    let (config, warnings) = Config::parse_str(
        r#"
[capture]
restore_token = "   "

[translation.deepseek]
api_key = "  "
"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config.capture.restore_token, None);
    assert_eq!(config.translation.openai.api_key, None);
}

#[test]
fn game_notes_and_credentials_roundtrip() {
    let (mut config, _) = Config::parse_str(
        r#"
[general]
game_notes = "Final Fantasy glossary: 魔晄 = mako"

[capture]
restore_token = "token-123"

[translation.deepseek]
api_key = "sk-test"
"#,
    )
    .unwrap();
    assert_eq!(
        config.general.game_notes,
        "Final Fantasy glossary: 魔晄 = mako"
    );
    assert_eq!(
        config.capture.restore_token.as_ref().map(|s| s.expose()),
        Some("token-123")
    );
    assert_eq!(
        config
            .translation
            .openai
            .api_key
            .as_ref()
            .map(|s| s.expose()),
        Some("sk-test")
    );

    config.capture.fps = 6;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");
    config.save(&path).unwrap();
    let loaded = Config::load(&path);
    assert_eq!(loaded.config, config);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
}

#[test]
fn save_creates_owner_only_file_and_replaces_atomically() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");
    let mut config = Config::default();
    config.capture.fps = 5;
    config.save(&path).unwrap();

    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "config file mode was {mode:o}");

    config.capture.fps = 7;
    config.save(&path).unwrap();
    let loaded = Config::load(&path);
    assert_eq!(loaded.config.capture.fps, 7);

    let entries: Vec<_> = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        entries,
        vec!["config.toml".to_string()],
        "temp file was left behind"
    );
}

#[test]
fn dialogue_and_panel_settings_roundtrip() {
    let (mut config, warnings) = Config::parse_str(
        r#"
[pipeline]
min_text_chars = 20

[dialogue]
advance_mode = "manual"
min_visible_ms = 250
max_pending_lines = 4

[overlay]
history_slots = 0
slot_lines = 4
previous_alpha = 0.25
placeholder = "dots"

[translation]
max_in_flight = 5
"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config.pipeline.min_text_chars, 20);
    assert_eq!(config.dialogue.advance_mode, AdvanceMode::Manual);
    assert_eq!(config.dialogue.min_visible_ms, 250);
    assert_eq!(config.dialogue.max_pending_lines, 4);
    assert_eq!(config.overlay.style.history_slots, 0);
    assert_eq!(config.overlay.style.slot_lines, 4);
    assert_eq!(config.overlay.style.previous_alpha, 0.25);
    assert_eq!(config.overlay.style.placeholder, PlaceholderMode::Dots);
    assert_eq!(config.translation.max_in_flight, 5);

    config.overlay.style.placeholder = PlaceholderMode::None;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");
    config.save(&path).unwrap();
    let loaded = Config::load(&path);
    assert_eq!(loaded.config, config);
    assert_eq!(loaded.config.pipeline.min_text_chars, 20);
    assert_eq!(loaded.config.dialogue.advance_mode, AdvanceMode::Manual);
    assert_eq!(
        loaded.config.overlay.style.placeholder,
        PlaceholderMode::None
    );
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
}

#[test]
fn overlay_font_family_roundtrips_and_is_omitted_when_unset() {
    let (mut config, warnings) = Config::parse_str(
        r#"
[overlay]
font_family = "  Noto Sans  "
"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        config.overlay.style.font_family.as_deref(),
        Some("Noto Sans")
    );

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");
    config.save(&path).unwrap();
    let loaded = Config::load(&path);
    assert_eq!(
        loaded.config.overlay.style.font_family.as_deref(),
        Some("Noto Sans")
    );
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);

    config.overlay.style.font_family = None;
    let toml = config.to_toml_string().unwrap();
    assert!(!toml.contains("font_family"), "{toml}");
}

#[test]
fn blank_overlay_font_family_means_system_default() {
    let (config, warnings) = Config::parse_str(
        r#"
[overlay]
font_family = "   "
"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config.overlay.style.font_family, None);
}

#[test]
fn invalid_overlay_font_family_warns_and_falls_back() {
    let (config, warnings) = Config::parse_str(&format!(
        "[overlay]\nfont_family = \"{}\"\n",
        "x".repeat(129)
    ))
    .unwrap();
    assert_eq!(config.overlay.style.font_family, None);
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("overlay.font_family")),
        "{warnings:?}"
    );
}

#[test]
fn overlay_text_align_parses_defaults_warns_and_roundtrips() {
    let (config, warnings) = Config::parse_str("[overlay]\nfont_size = 24.0\n").unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config.overlay.style.text_align, TextAlign::Left);

    for (value, expected) in [
        ("left", TextAlign::Left),
        ("center", TextAlign::Center),
        ("right", TextAlign::Right),
    ] {
        let (config, warnings) =
            Config::parse_str(&format!("[overlay]\ntext_align = \"{value}\"\n")).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(config.overlay.style.text_align, expected);
    }

    let (config, warnings) = Config::parse_str("[overlay]\ntext_align = \"sideways\"\n").unwrap();
    assert_eq!(config.overlay.style.text_align, TextAlign::Left);
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("overlay.text_align")),
        "{warnings:?}"
    );

    let mut config = Config::default();
    config.overlay.style.text_align = TextAlign::Center;
    let toml = config.to_toml_string().unwrap();
    assert!(toml.contains("text_align = \"center\""), "{toml}");
}

#[test]
fn max_lines_is_ignored_with_a_deprecation_warning() {
    let (config, warnings) = Config::parse_str(
        r#"
[overlay]
max_lines = 7
slot_lines = 3
"#,
    )
    .unwrap();
    assert_eq!(config.overlay.style.slot_lines, 3);
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("max_lines") && warning.contains("deprecated")),
        "{warnings:?}"
    );
}

#[test]
fn the_documented_config_parses_without_warnings() {
    let text = include_str!("../../../tests/fixtures/config/documented.toml");
    let (config, warnings) = Config::parse_str(text).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config, Config::default());
    assert_eq!(config.dialogue.advance_mode, AdvanceMode::Auto);
    assert_eq!(config.overlay.style.history_slots, 2);
    assert_eq!(config.translation.max_in_flight, 3);
}

#[test]
fn custom_filter_patterns_sanitize_and_roundtrip() {
    let (config, warnings) = Config::parse_str(
        r#"
[pipeline]
filter_patterns = [
    "  (?i)\\b[A-Z]{2}\\s?\\d{4}\\b  ",
    "",
    "   ",
    "(unclosed",
    "\\bHUD\\b",
]
"#,
    )
    .unwrap();

    assert_eq!(
        config.pipeline.filter_patterns,
        vec![r"(?i)\b[A-Z]{2}\s?\d{4}\b", r"\bHUD\b"]
    );
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("is invalid"), "{warnings:?}");

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");
    config.save(&path).unwrap();
    let loaded = Config::load(&path);
    assert_eq!(
        loaded.config.pipeline.filter_patterns,
        config.pipeline.filter_patterns
    );
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);

    let toml = config.to_toml_string().unwrap();
    assert!(toml.contains("filter_patterns"), "{toml}");
}

#[test]
fn invalid_filter_patterns_refuse_to_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");

    let mut config = Config::default();
    config.pipeline.filter_patterns = vec!["(unclosed".into()];
    assert!(config.save(&path).is_err());

    let mut config = Config::default();
    config.pipeline.filter_patterns = vec!["a".repeat(513)];
    assert!(config.save(&path).is_err());

    let mut config = Config::default();
    config.pipeline.filter_patterns = (0..65).map(|index| format!("w{index}")).collect();
    assert!(config.save(&path).is_err());
}

#[test]
fn invalid_dialogue_ranges_refuse_to_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");

    let mut config = Config::default();
    config.dialogue.min_visible_ms = 10_001;
    assert!(config.save(&path).is_err());

    let mut config = Config::default();
    config.dialogue.max_pending_lines = 0;
    assert!(config.save(&path).is_err());

    let mut config = Config::default();
    config.pipeline.min_text_chars = 101;
    assert!(config.save(&path).is_err());

    let mut config = Config::default();
    config.pipeline.idle_unlock_threshold = 0.01;
    assert!(config.save(&path).is_err());

    let mut config = Config::default();
    config.pipeline.idle_deep_sample_ms = 1000;
    assert!(config.save(&path).is_err());

    let mut config = Config::default();
    config.pipeline.idle_passes = 0;
    assert!(config.save(&path).is_err());

    let mut config = Config::default();
    config.overlay.style.history_slots = 5;
    assert!(config.save(&path).is_err());

    let mut config = Config::default();
    config.overlay.style.slot_lines = 0;
    assert!(config.save(&path).is_err());

    let mut config = Config::default();
    config.overlay.style.previous_alpha = 1.5;
    assert!(config.save(&path).is_err());

    let mut config = Config::default();
    config.translation.max_in_flight = 6;
    assert!(config.save(&path).is_err());
}

#[test]
fn an_existing_version_one_config_loads_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        r#"
version = 1

[general]
target_language = "en"

[pipeline]
linger_ms = 500

[overlay]
font_size = 24.0
max_lines = 4
"#,
    )
    .unwrap();

    let loaded = Config::load(&path);
    assert_eq!(loaded.config.general.target_language, "en");
    assert_eq!(loaded.config.pipeline.linger_ms, 500);
    assert_eq!(loaded.config.pipeline.min_text_chars, 15);
    assert_eq!(loaded.config.overlay.style.font_size, 24.0);
    assert_eq!(loaded.config.overlay.style.slot_lines, 2);
    assert_eq!(loaded.config.dialogue.advance_mode, AdvanceMode::Auto);
    assert!(
        loaded
            .warnings
            .iter()
            .any(|warning| warning.contains("max_lines")),
        "{:?}",
        loaded.warnings
    );
}

#[test]
fn invalid_config_refuses_to_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");
    let mut config = Config::default();
    config.capture.fps = 0;
    assert!(config.save(&path).is_err());
    assert!(!path.exists());
}

#[test]
fn config_debug_redacts_credentials_and_tokens() {
    use overglot_core::SecretString;

    let mut config = Config::default();
    config.translation.openai.api_key = Some(SecretString::new("sk-super-secret"));
    config.capture.restore_token = Some(SecretString::new("portal-token-secret"));

    let debug = format!("{config:?}");
    assert!(!debug.contains("sk-super-secret"), "{debug}");
    assert!(!debug.contains("portal-token-secret"), "{debug}");
    assert!(debug.contains("[REDACTED]"), "{debug}");

    // Serialization still persists the real values for the owner-only file.
    let toml = config.to_toml_string().unwrap();
    assert!(toml.contains("sk-super-secret"));
    assert!(toml.contains("portal-token-secret"));
}

#[test]
fn overlay_position_modes_parse_and_serialize() {
    use overglot_core::{ManualPosition, OverlayPosition};

    let (config, warnings) = Config::parse_str(
        r#"
version = 2
[overlay]
placement = "overlay"
gap_px = 40
manual_x = 320
manual_y = 640
"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config.overlay.position.placement, OverlayPlacement::Overlay);
    assert_eq!(config.overlay.position.gap_px, 40);
    assert_eq!(
        config.overlay.position.manual,
        Some(ManualPosition { x: 320, y: 640 })
    );

    let toml = config.to_toml_string().unwrap();
    assert!(toml.contains("placement = \"overlay\""), "{toml}");
    assert!(toml.contains("manual_x = 320"), "{toml}");
    let (roundtrip, warnings) = Config::parse_str(&toml).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(roundtrip.overlay.position, config.overlay.position);
    assert_eq!(config.overlay.position, {
        OverlayPosition {
            placement: OverlayPlacement::Overlay,
            gap_px: 40,
            manual: Some(ManualPosition { x: 320, y: 640 }),
        }
    });
}

#[test]
fn manual_without_coordinates_falls_back_with_a_warning() {
    let (config, warnings) = Config::parse_str(
        r#"
version = 2
[overlay]
placement = "manual"
manual_x = 100
"#,
    )
    .unwrap();
    assert_eq!(config.overlay.position.placement, OverlayPlacement::Below);
    assert_eq!(config.overlay.position.manual, None);
    assert!(
        warnings.iter().any(|warning| warning.contains("manual")),
        "{warnings:?}"
    );
}

#[test]
fn manual_coordinates_outside_the_supported_range_are_dropped() {
    let (config, warnings) = Config::parse_str(
        r#"
version = 2
[overlay]
placement = "manual"
manual_x = -1
manual_y = 20
"#,
    )
    .unwrap();
    assert_eq!(config.overlay.position.placement, OverlayPlacement::Below);
    assert_eq!(config.overlay.position.manual, None);
    assert!(
        warnings.iter().any(|warning| warning.contains("manual")),
        "{warnings:?}"
    );
}

#[test]
fn region_cutouts_are_optional_and_round_trip() {
    let (config, warnings) = Config::parse_str(
        r#"
version = 2
[region]
x = 0.2
y = 0.2
w = 0.6
h = 0.4

[[region.cutouts]]
x = 0.2
y = 0.2
w = 0.2
h = 0.1
"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let expected = Cutout::new(0.2, 0.2, 0.2, 0.1).unwrap();
    assert_eq!(config.region.cutouts(), &[expected]);

    let toml = config.to_toml_string().unwrap();
    assert!(toml.contains("cutouts"), "{toml}");
    let (roundtrip, warnings) = Config::parse_str(&toml).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(roundtrip.region, config.region);

    let without_cutouts = Config::default().to_toml_string().unwrap();
    assert!(!without_cutouts.contains("cutouts"), "{without_cutouts}");
}

#[test]
fn invalid_region_cutouts_are_ignored_with_a_warning() {
    let (config, warnings) = Config::parse_str(
        r#"
version = 2
[region]
x = 0.2
y = 0.2
w = 0.6
h = 0.4

[[region.cutouts]]
x = 0.4
y = 0.3
w = 0.1
h = 0.1
"#,
    )
    .unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("region: invalid cutouts"),
        "{warnings:?}"
    );
    assert!(warnings[0].contains("touch an edge"), "{warnings:?}");
    assert_eq!(config.region, Region::new(0.2, 0.2, 0.6, 0.4).unwrap());
}

#[test]
fn overlay_mode_defaults_to_panel_and_roundtrips_in_place() {
    use overglot_core::OverlayMode;

    let config = Config::default();
    assert_eq!(config.overlay.mode, OverlayMode::Panel);

    let (mut config, warnings) = Config::parse_str(
        r#"
version = 2
[overlay]
mode = "in_place"
"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config.overlay.mode, OverlayMode::InPlace);

    config.overlay.mode = OverlayMode::InPlace;
    let toml = config.to_toml_string().unwrap();
    assert!(toml.contains("mode = \"in_place\""), "{toml}");
    let (roundtrip, warnings) = Config::parse_str(&toml).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(roundtrip.overlay.mode, OverlayMode::InPlace);
}

#[test]
fn invalid_overlay_mode_warns_and_falls_back_to_panel() {
    use overglot_core::OverlayMode;

    let (config, warnings) = Config::parse_str(
        r#"
version = 2
[overlay]
mode = "sometimes"
"#,
    )
    .unwrap();
    assert_eq!(config.overlay.mode, OverlayMode::Panel);
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("overlay.mode")),
        "{warnings:?}"
    );
}

#[test]
fn in_place_grouping_defaults_to_background_and_roundtrips_nearby() {
    use overglot_core::InPlaceGrouping;

    let config = Config::default();
    assert_eq!(
        config.overlay.in_place_grouping,
        InPlaceGrouping::Background
    );

    let toml = config.to_toml_string().unwrap();
    assert!(
        toml.contains("in_place_grouping = \"background\""),
        "{toml}"
    );
    let (roundtrip, warnings) = Config::parse_str(&toml).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        roundtrip.overlay.in_place_grouping,
        InPlaceGrouping::Background
    );

    let (config, warnings) = Config::parse_str(
        r#"
version = 2
[overlay]
in_place_grouping = "nearby"
"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config.overlay.in_place_grouping, InPlaceGrouping::Nearby);
}

#[test]
fn invalid_in_place_grouping_warns_and_falls_back_to_background() {
    use overglot_core::InPlaceGrouping;

    let (config, warnings) = Config::parse_str(
        r#"
version = 2
[overlay]
in_place_grouping = "sometimes"
"#,
    )
    .unwrap();
    assert_eq!(
        config.overlay.in_place_grouping,
        InPlaceGrouping::Background
    );
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("overlay.in_place_grouping")),
        "{warnings:?}"
    );
}
