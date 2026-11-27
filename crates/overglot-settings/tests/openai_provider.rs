use overglot_settings::{Config, ProviderPreset};

#[test]
fn openai_provider_defaults_are_the_deepseek_preset() {
    let config = Config::default();
    assert_eq!(config.translation.openai.preset, ProviderPreset::DeepSeek);
    assert_eq!(
        config.translation.openai.base_url,
        "https://api.deepseek.com"
    );
    assert_eq!(config.translation.openai.model, "deepseek-flash");
    assert!(config.translation.openai.stream);
    assert!(config.translation.openai.api_key_required);
    assert_eq!(config.translation.openai.api_key, None);
    assert_eq!(config.translation.openai.extra_body, None);
    assert_eq!(config.pipeline.growth_settle_ms, 1000);
}

#[test]
fn provider_id_preserves_the_deepseek_cache_identity_and_separates_custom_endpoints() {
    let config = Config::default();
    assert_eq!(config.translation.openai.provider_id(), "deepseek");

    let mut custom = config.translation.openai.clone();
    custom.preset = ProviderPreset::Generic;
    custom.base_url = "http://127.0.0.1:8015/v1".into();
    assert_eq!(custom.provider_id(), "openai:http://127.0.0.1:8015/v1");
}

#[test]
fn legacy_deepseek_section_migrates_to_openai() {
    let (config, warnings) = Config::parse_str(
        r#"
version = 1
[translation.deepseek]
model = "deepseek-chat"
context_lines = 2
min_context_chars = 10
timeout_ms = 7000
api_key = "sk-legacy"
"#,
    )
    .unwrap();

    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config.translation.openai.model, "deepseek-chat");
    assert_eq!(config.translation.openai.context_lines, 2);
    assert_eq!(config.translation.openai.min_context_chars, 10);
    assert_eq!(config.translation.openai.timeout_ms, 7000);
    assert_eq!(
        config
            .translation
            .openai
            .api_key
            .as_ref()
            .map(|key| key.expose()),
        Some("sk-legacy")
    );
    assert_eq!(config.translation.openai.preset, ProviderPreset::DeepSeek);

    let toml = config.to_toml_string().unwrap();
    assert!(toml.contains("[translation.openai]"), "{toml}");
    assert!(!toml.contains("[translation.deepseek]"), "{toml}");
}

#[test]
fn custom_openai_endpoint_roundtrips() {
    let (config, warnings) = Config::parse_str(
        r#"
version = 1
[pipeline]
growth_settle_ms = 0

[translation.openai]
preset = "generic"
base_url = "http://127.0.0.1:8015/v1"
model = "qwen2.5-1.5b-instruct"
api_key_required = false
stream = false
timeout_ms = 9000
context_lines = 1
min_context_chars = 5
extra_body = '{"top_p":0.9}'
"#,
    )
    .unwrap();

    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config.pipeline.growth_settle_ms, 0);
    assert_eq!(config.translation.openai.preset, ProviderPreset::Generic);
    assert_eq!(
        config.translation.openai.base_url,
        "http://127.0.0.1:8015/v1"
    );
    assert_eq!(config.translation.openai.model, "qwen2.5-1.5b-instruct");
    assert!(!config.translation.openai.api_key_required);
    assert!(!config.translation.openai.stream);
    assert_eq!(
        config.translation.openai.extra_body.as_deref(),
        Some(r#"{"top_p":0.9}"#)
    );

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");
    config.save(&path).unwrap();
    let loaded = Config::load(&path);
    assert_eq!(loaded.config, config);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
}

#[test]
fn invalid_openai_values_warn_and_fall_back() {
    let (config, warnings) = Config::parse_str(
        r#"
version = 1
[pipeline]
growth_settle_ms = 99999

[translation.openai]
preset = "nonsense"
base_url = "not-a-url"
model = "  "
timeout_ms = 1
context_lines = 99
min_context_chars = 99999
extra_body = "[]"
"#,
    )
    .unwrap();

    let defaults = Config::default();
    assert_eq!(config.pipeline.growth_settle_ms, 1000);
    assert_eq!(
        config.translation.openai.preset,
        defaults.translation.openai.preset
    );
    assert_eq!(
        config.translation.openai.base_url,
        defaults.translation.openai.base_url
    );
    assert_eq!(
        config.translation.openai.model,
        defaults.translation.openai.model
    );
    assert_eq!(config.translation.openai.timeout_ms, 5000);
    assert_eq!(config.translation.openai.context_lines, 3);
    assert_eq!(config.translation.openai.min_context_chars, 20);
    assert_eq!(config.translation.openai.extra_body, None);

    for field in [
        "pipeline.growth_settle_ms",
        "translation.openai.preset",
        "translation.openai.base_url",
        "translation.openai.model",
        "translation.openai.timeout_ms",
        "translation.openai.context_lines",
        "translation.openai.min_context_chars",
        "translation.openai.extra_body",
    ] {
        assert!(
            warnings.iter().any(|warning| warning.contains(field)),
            "missing warning for {field}: {warnings:?}"
        );
    }
}

#[test]
fn invalid_provider_settings_refuse_to_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");

    let mut config = Config::default();
    config.translation.openai.base_url = "ftp://example.com".into();
    assert!(config.save(&path).is_err());

    let mut config = Config::default();
    config.translation.openai.timeout_ms = 1;
    assert!(config.save(&path).is_err());

    let mut config = Config::default();
    config.pipeline.growth_settle_ms = 10_001;
    assert!(config.save(&path).is_err());

    let mut config = Config::default();
    config.translation.openai.extra_body = Some("[]".into());
    assert!(config.save(&path).is_err());
}
