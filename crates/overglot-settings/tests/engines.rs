use overglot_core::{EngineKind, SecretString};
use overglot_settings::{Config, chain_disable, chain_enable, chain_make_primary, chain_move};

#[test]
fn defaults_reproduce_the_single_openai_engine() {
    let config = Config::default();
    assert_eq!(config.translation.engines, vec![EngineKind::OpenAi]);
    assert_eq!(config.translation.primary(), EngineKind::OpenAi);
    assert_eq!(config.translation.ollama.host, "http://127.0.0.1:11434");
    assert_eq!(config.translation.ollama.model, "");
    assert!(config.translation.ollama.stream);
    assert_eq!(config.translation.deepl.api_key, None);
}

#[test]
fn a_legacy_config_migrates_to_the_openai_engine() {
    let (config, warnings) = Config::parse_str(
        r#"
version = 1
[translation.openai]
preset = "generic"
base_url = "http://127.0.0.1:8015/v1"
model = "qwen2.5"
api_key_required = false
"#,
    )
    .unwrap();

    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config.translation.engines, vec![EngineKind::OpenAi]);
    assert_eq!(config.translation.openai.model, "qwen2.5");
}

#[test]
fn unknown_engine_kinds_are_dropped_with_a_warning() {
    let (config, warnings) = Config::parse_str(
        r#"
version = 1
[translation]
engines = ["openai", "transformer", "ollama"]
[translation.ollama]
host = "http://127.0.0.1:11434"
model = "qwen2.5:3b"
"#,
    )
    .unwrap();

    assert_eq!(
        config.translation.engines,
        vec![EngineKind::OpenAi, EngineKind::Ollama]
    );
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("transformer")),
        "{warnings:?}"
    );
}

#[test]
fn duplicate_engines_keep_the_first_occurrence() {
    let (config, warnings) = Config::parse_str(
        r#"
version = 1
[translation]
engines = ["deepl", "deepl", "google"]
[translation.deepl]
api_key = "key"
"#,
    )
    .unwrap();

    assert_eq!(
        config.translation.engines,
        vec![EngineKind::Deepl, EngineKind::Google]
    );
    assert!(warnings.iter().any(|warning| warning.contains("duplicate")));
}

#[test]
fn an_emptied_engine_list_falls_back_to_the_default() {
    let (config, warnings) = Config::parse_str(
        r#"
version = 1
[translation]
engines = ["transformer"]
"#,
    )
    .unwrap();

    assert_eq!(config.translation.engines, vec![EngineKind::OpenAi]);
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("no usable engines left")),
        "{warnings:?}"
    );
}

#[test]
fn missing_engine_blocks_take_defaults() {
    let (config, warnings) = Config::parse_str(
        r#"
version = 1
[translation]
engines = ["ollama", "deepl", "google", "bergamot"]
"#,
    )
    .unwrap();

    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(config.translation.ollama.host, "http://127.0.0.1:11434");
    assert_eq!(config.translation.ollama.model, "");
    assert_eq!(config.translation.deepl.api_key, None);
}

#[test]
fn ollama_and_deepl_settings_roundtrip() {
    let mut config = Config::default();
    config.translation.engines = vec![EngineKind::Ollama, EngineKind::Deepl];
    config.translation.ollama.model = "qwen2.5:3b".into();
    config.translation.ollama.stream = false;
    config.translation.deepl.api_key = Some(SecretString::new("a1b2c3d4-e5f6:fx"));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");
    config.save(&path).unwrap();
    let loaded = Config::load(&path);

    assert_eq!(
        loaded.warnings,
        Vec::<String>::new(),
        "{:?}",
        loaded.warnings
    );
    assert_eq!(
        loaded.config.translation.engines,
        vec![EngineKind::Ollama, EngineKind::Deepl]
    );
    assert_eq!(loaded.config.translation.ollama.model, "qwen2.5:3b");
    assert!(!loaded.config.translation.ollama.stream);
    assert_eq!(
        loaded
            .config
            .translation
            .deepl
            .api_key
            .as_ref()
            .map(|key| key.expose()),
        Some("a1b2c3d4-e5f6:fx")
    );
    // The key persists in the owner-only config file, but its Debug/Display
    // forms are always redacted.
    assert_ne!(
        format!("{:?}", loaded.config.translation.deepl.api_key),
        "a1b2c3d4-e5f6:fx"
    );
    assert!(format!("{:?}", loaded.config.translation.deepl).contains("[REDACTED]"));
}

#[test]
fn enabling_ollama_without_a_model_refuses_to_save() {
    let mut config = Config::default();
    config.translation.engines = vec![EngineKind::OpenAi, EngineKind::Ollama];
    assert!(config.to_toml_string().is_err());

    config.translation.ollama.model = "qwen2.5:3b".into();
    assert!(config.to_toml_string().is_ok());
}

#[test]
fn an_invalid_ollama_host_refuses_to_save() {
    let mut config = Config::default();
    config.translation.engines = vec![EngineKind::Ollama];
    config.translation.ollama.model = "m".into();
    config.translation.ollama.host = "127.0.0.1:11434".into();
    assert!(config.to_toml_string().is_err());
}

#[test]
fn an_empty_engine_list_refuses_to_save() {
    let mut config = Config::default();
    config.translation.engines.clear();
    assert!(config.to_toml_string().is_err());
}

#[test]
fn engine_identities_follow_the_per_engine_scheme() {
    let mut config = Config::default();
    assert_eq!(
        config
            .translation
            .engine_identity(EngineKind::OpenAi, "ja", "ru", None),
        "deepseek"
    );
    config.translation.openai.base_url = "http://127.0.0.1:8015/v1".into();
    config.translation.openai.preset = overglot_settings::ProviderPreset::Generic;
    assert_eq!(
        config
            .translation
            .engine_identity(EngineKind::OpenAi, "ja", "ru", None),
        "openai:http://127.0.0.1:8015/v1"
    );

    config.translation.ollama.model = "qwen2.5:3b".into();
    assert_eq!(
        config
            .translation
            .engine_identity(EngineKind::Ollama, "ja", "ru", None),
        "ollama:http://127.0.0.1:11434:qwen2.5:3b"
    );
    assert_eq!(
        config
            .translation
            .engine_identity(EngineKind::Deepl, "ja", "ru", None),
        "deepl"
    );
    assert_eq!(
        config
            .translation
            .engine_identity(EngineKind::Google, "ja", "ru", None),
        "google"
    );
    assert_eq!(
        config
            .translation
            .engine_identity(EngineKind::Bergamot, "ja", "ru", Some("v2")),
        "bergamot:ja-ru:v2"
    );
    assert_eq!(
        config
            .translation
            .engine_identity(EngineKind::Bergamot, "ja", "ru", None),
        "bergamot:ja-ru:missing"
    );

    assert_eq!(
        config.translation.engine_model(EngineKind::OpenAi, None),
        "deepseek-flash"
    );
    assert_eq!(
        config.translation.engine_model(EngineKind::Ollama, None),
        "qwen2.5:3b"
    );
    assert_eq!(config.translation.engine_model(EngineKind::Deepl, None), "");
    assert_eq!(
        config
            .translation
            .engine_model(EngineKind::Bergamot, Some("v2")),
        "v2"
    );
}

#[test]
fn chain_helpers_enable_order_and_disable() {
    let base = [EngineKind::OpenAi];

    assert_eq!(
        chain_enable(&base, EngineKind::Ollama),
        vec![EngineKind::OpenAi, EngineKind::Ollama]
    );
    assert_eq!(
        chain_enable(&base, EngineKind::OpenAi),
        vec![EngineKind::OpenAi],
        "enabling an enabled engine keeps it in place"
    );

    let chain = vec![EngineKind::OpenAi, EngineKind::Ollama, EngineKind::Deepl];
    assert_eq!(
        chain_make_primary(&chain, EngineKind::Deepl),
        vec![EngineKind::Deepl, EngineKind::OpenAi, EngineKind::Ollama]
    );
    assert_eq!(
        chain_move(&chain, EngineKind::Deepl, true),
        vec![EngineKind::OpenAi, EngineKind::Deepl, EngineKind::Ollama]
    );
    assert_eq!(
        chain_move(&chain, EngineKind::Deepl, false),
        vec![EngineKind::OpenAi, EngineKind::Ollama, EngineKind::Deepl],
        "moving the last entry down keeps the order"
    );
    assert_eq!(
        chain_disable(&chain, EngineKind::Ollama),
        vec![EngineKind::OpenAi, EngineKind::Deepl]
    );
    assert_eq!(
        chain_disable(&[EngineKind::Deepl], EngineKind::Deepl),
        vec![EngineKind::Deepl],
        "the only engine cannot be disabled"
    );
    let _ = chain_enable; // used above
}
