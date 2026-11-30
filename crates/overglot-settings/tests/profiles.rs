use std::fs;

use overglot_core::{AdvanceMode, Cutout, Region, SourceLanguage, TranslationStyle};
use overglot_settings::{
    ConfigError, DEFAULT_PROFILE_SLUG, Profile, ProfileStore, SettingsController, SettingsDraft,
    UiLanguage,
};

fn controller() -> (tempfile::TempDir, SettingsController) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");
    (dir, SettingsController::load(path))
}

fn region() -> Region {
    Region::new(0.2, 0.7, 0.6, 0.2).unwrap()
}

#[test]
fn version_one_config_migrates_into_the_default_profile() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        r#"
version = 1

[general]
source_language = "ja"
target_language = "en"
game_notes = "glossary"

[region]
x = 0.2
y = 0.7
w = 0.6
h = 0.2

[setup]
region_confirmed = true
languages_confirmed = true

[capture]
fps = 6
"#,
    )
    .unwrap();

    let controller = SettingsController::load(&path);
    assert_eq!(controller.active_profile_slug(), DEFAULT_PROFILE_SLUG);
    assert_eq!(
        controller.config().general.source_language,
        SourceLanguage::Ja
    );
    assert_eq!(controller.config().general.target_language, "en");
    assert_eq!(controller.config().general.game_notes, "glossary");
    assert_eq!(controller.config().region, region());
    assert!(controller.config().setup.region_confirmed);
    assert_eq!(controller.config().capture.fps, 6);

    let profile_path = controller.profiles_dir().join("default.toml");
    assert!(profile_path.is_file(), "default profile was not written");
    assert!(
        path.with_file_name("config.toml.v1.bak").is_file(),
        "migration backup is missing"
    );
    let global_text = fs::read_to_string(&path).unwrap();
    assert!(global_text.contains("version = 2"));
    assert!(global_text.contains("active_profile = \"default\""));
    let profile_text = fs::read_to_string(profile_path).unwrap();
    assert!(profile_text.contains("source_language = \"ja\""));
    assert!(profile_text.contains("advance_mode"));
}

#[test]
fn update_splits_profile_and_global_fields() {
    let (_dir, mut controller) = controller();
    controller
        .update(|config| {
            config.general.target_language = "en".into();
            config.general.game_notes = "game-specific".into();
            config.general.translation_style = TranslationStyle::Gangster;
            config.capture.fps = 7;
        })
        .unwrap();

    let profile_text = fs::read_to_string(controller.profiles_dir().join("default.toml")).unwrap();
    let global_text = fs::read_to_string(controller.path()).unwrap();
    assert!(profile_text.contains("target_language = \"en\""));
    assert!(profile_text.contains("game-specific"));
    assert!(profile_text.contains("translation_style = \"gangster\""));
    assert!(global_text.contains("fps = 7"));
    // The global document keeps its own values as defaults for new profiles.
    assert!(global_text.contains("target_language = \"ru\""));
    assert!(global_text.contains("translation_style = \"neutral\""));
    assert!(!global_text.contains("game-specific"));
}

#[test]
fn interface_language_is_global_and_never_written_to_a_profile() {
    let (_dir, mut controller) = controller();
    controller
        .update(|config| config.ui.language = UiLanguage::English)
        .unwrap();

    let profile_text = fs::read_to_string(controller.profiles_dir().join("default.toml")).unwrap();
    let global_text = fs::read_to_string(controller.path()).unwrap();
    assert!(
        global_text.contains("[ui]") && global_text.contains("language = \"en\""),
        "{global_text}"
    );
    assert!(!profile_text.contains("[ui]"), "{profile_text}");
    assert_eq!(controller.config().ui.language, UiLanguage::English);

    let reloaded = SettingsController::load(controller.path());
    assert_eq!(reloaded.config().ui.language, UiLanguage::English);

    controller.create_profile("Second").unwrap();
    assert_eq!(controller.config().ui.language, UiLanguage::English);
    let second = fs::read_to_string(controller.profiles_dir().join("second.toml")).unwrap();
    assert!(!second.contains("[ui]"), "{second}");
    assert_eq!(controller.config().ui.language, UiLanguage::English);
}

#[test]
fn update_splits_the_idle_mode_toggle_into_the_active_profile() {
    let (_dir, mut controller) = controller();
    controller
        .update(|config| config.dialogue.static_content_idle = true)
        .unwrap();

    let profile_text = fs::read_to_string(controller.profiles_dir().join("default.toml")).unwrap();
    let global_text = fs::read_to_string(controller.path()).unwrap();
    assert!(
        profile_text.contains("static_content_idle = true"),
        "{profile_text}"
    );
    // The global document keeps its own value as the default for new profiles.
    assert!(
        global_text.contains("static_content_idle = false"),
        "{global_text}"
    );
}

#[test]
fn selecting_a_profile_applies_its_idle_mode() {
    let (_dir, mut controller) = controller();
    controller
        .update(|config| config.dialogue.static_content_idle = true)
        .unwrap();
    let slug = controller.create_profile("Idle off game").unwrap();
    // A new profile starts from the global default (off)...
    assert!(!controller.config().dialogue.static_content_idle);
    // ...and switching back restores the saved toggle without a restart.
    controller.select_profile(DEFAULT_PROFILE_SLUG).unwrap();
    assert!(controller.config().dialogue.static_content_idle);
    controller.select_profile(&slug).unwrap();
    assert!(!controller.config().dialogue.static_content_idle);
}

#[test]
fn update_splits_filter_patterns_into_the_active_profile() {
    let (_dir, mut controller) = controller();
    let pattern = r"(?i)\b[A-Z]{2}\s?\d{4}\b".to_owned();
    controller
        .update(|config| config.pipeline.filter_patterns = vec![pattern.clone()])
        .unwrap();

    let profile_text = fs::read_to_string(controller.profiles_dir().join("default.toml")).unwrap();
    let global_text = fs::read_to_string(controller.path()).unwrap();
    assert!(profile_text.contains("filter_patterns"), "{profile_text}");
    assert!(profile_text.contains("A-Z"), "{profile_text}");
    // The global document keeps its own default for new profiles.
    assert!(
        global_text.contains("filter_patterns = []"),
        "{global_text}"
    );

    let reloaded = SettingsController::load(controller.path());
    assert_eq!(reloaded.config().pipeline.filter_patterns, vec![pattern]);
}

#[test]
fn selecting_a_profile_applies_its_filter_patterns() {
    let (_dir, mut controller) = controller();
    controller
        .update(|config| config.pipeline.filter_patterns = vec![r"(?i)\b[A-Z]{2}\s?\d{4}\b".into()])
        .unwrap();
    let slug = controller.create_profile("Settings off game").unwrap();
    assert!(
        controller.config().pipeline.filter_patterns.is_empty(),
        "a new profile uses the empty global default"
    );

    controller.select_profile(DEFAULT_PROFILE_SLUG).unwrap();
    assert_eq!(
        controller.config().pipeline.filter_patterns,
        vec![r"(?i)\b[A-Z]{2}\s?\d{4}\b"]
    );
    controller.select_profile(&slug).unwrap();
    assert!(controller.config().pipeline.filter_patterns.is_empty());
}

#[test]
fn duplicate_profile_copies_filter_patterns() {
    let (_dir, mut controller) = controller();
    let pattern = r"(?i)\bHUD\b".to_owned();
    controller
        .update(|config| config.pipeline.filter_patterns = vec![pattern.clone()])
        .unwrap();
    let slug = controller
        .duplicate_profile(DEFAULT_PROFILE_SLUG, "Filter copy")
        .unwrap();
    let store = ProfileStore::new(controller.profiles_dir());
    let (profile, _) = store.load(&slug).unwrap();
    assert_eq!(profile.filter_patterns, vec![pattern]);
}

#[test]
fn new_profiles_inherit_the_global_filter_pattern_default() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        r#"
version = 2

[pipeline]
filter_patterns = ["(?i)\\bHUD\\b"]
"#,
    )
    .unwrap();

    let mut controller = SettingsController::load(&path);
    assert_eq!(
        controller.config().pipeline.filter_patterns,
        vec![r"(?i)\bHUD\b"]
    );
    let slug = controller.create_profile("Game B").unwrap();
    let store = ProfileStore::new(controller.profiles_dir());
    let (profile, _) = store.load(&slug).unwrap();
    assert_eq!(profile.filter_patterns, vec![r"(?i)\bHUD\b"]);
}

#[test]
fn profiles_create_duplicate_rename_and_delete() {
    let (_dir, mut controller) = controller();
    controller.set_region(region()).unwrap();
    controller.confirm_languages().unwrap();

    let slug = controller.create_profile("Elden Ring").unwrap();
    assert_eq!(slug, "elden-ring");
    assert_eq!(controller.active_profile_slug(), "elden-ring");
    let summaries = controller.profile_summaries();
    let active = summaries.iter().find(|summary| summary.active).unwrap();
    assert_eq!(active.name, "Elden Ring");
    assert!(
        !active.setup_complete,
        "a new profile must start unconfirmed"
    );

    controller.set_region(region()).unwrap();
    controller.confirm_languages().unwrap();
    let duplicate = controller
        .duplicate_profile("elden-ring", "Elden Ring 2")
        .unwrap();
    assert_eq!(duplicate, "elden-ring-2");
    let summaries = controller.profile_summaries();
    let copied = summaries.iter().find(|s| s.slug == duplicate).unwrap();
    assert!(copied.setup_complete, "duplicate must copy confirmations");

    controller.rename_profile(&duplicate, "ER Two").unwrap();
    assert_eq!(controller.active_profile_name(), "ER Two");
    assert_eq!(controller.active_profile_slug(), duplicate);

    controller.delete_profile(&duplicate).unwrap();
    assert_eq!(controller.active_profile_slug(), DEFAULT_PROFILE_SLUG);
    assert!(controller.delete_profile(DEFAULT_PROFILE_SLUG).is_err());
}

#[test]
fn selecting_a_profile_restores_it_after_restart() {
    let (_dir, mut controller) = controller();
    let slug = controller.create_profile("Game B").unwrap();
    controller
        .update(|config| {
            config.general.target_language = "en".into();
            config.general.translation_style = TranslationStyle::Fantasy;
            config.dialogue.advance_mode = AdvanceMode::Manual;
        })
        .unwrap();

    let reloaded = SettingsController::load(controller.path());
    assert_eq!(reloaded.active_profile_slug(), slug);
    assert_eq!(reloaded.config().general.target_language, "en");
    assert_eq!(
        reloaded.config().general.translation_style,
        TranslationStyle::Fantasy
    );
    assert_eq!(reloaded.config().dialogue.advance_mode, AdvanceMode::Manual);
}

#[test]
fn new_profiles_start_with_unconfirmed_setup_and_global_defaults() {
    let (_dir, mut controller) = controller();
    controller.set_region(region()).unwrap();
    controller.confirm_languages().unwrap();
    controller
        .update(|config| {
            config.general.target_language = "en".into();
            config.general.game_notes = "default notes".into();
        })
        .unwrap();

    let slug = controller.create_profile("Game B").unwrap();
    assert_eq!(controller.active_profile_slug(), slug);
    assert!(!controller.config().setup.region_confirmed);
    assert!(!controller.config().setup.languages_confirmed);
    assert_eq!(
        controller.config().general.target_language,
        "ru",
        "a new profile must use the global default, not the previous profile"
    );
    assert_eq!(controller.config().general.game_notes, "");
    assert_eq!(
        controller.config().general.translation_style,
        TranslationStyle::Neutral,
        "a new profile must use the global default style"
    );
    assert_eq!(controller.config().region, Region::default());
}

#[test]
fn new_profiles_inherit_the_global_translation_style() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        r#"
version = 2

[general]
translation_style = "military"
"#,
    )
    .unwrap();

    let mut controller = SettingsController::load(&path);
    assert_eq!(
        controller.config().general.translation_style,
        TranslationStyle::Military
    );
    controller.create_profile("Game B").unwrap();
    assert_eq!(
        controller.config().general.translation_style,
        TranslationStyle::Military
    );
}

#[test]
fn profile_translation_style_parses_and_falls_back_to_neutral() {
    let (profile, warnings) = Profile::parse_str(
        r#"
name = "Game B"
[general]
translation_style = "anime"
"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(profile.general.translation_style, TranslationStyle::Anime);

    let (missing, warnings) = Profile::parse_str("name = \"Game C\"\n").unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(missing.general.translation_style, TranslationStyle::Neutral);

    let (invalid, warnings) = Profile::parse_str(
        r#"
name = "Game D"
[general]
translation_style = "pirate"
"#,
    )
    .unwrap();
    assert_eq!(invalid.general.translation_style, TranslationStyle::Neutral);
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("profile.general.translation_style")),
        "{warnings:?}"
    );
}

#[test]
fn profile_cutouts_are_optional_and_invalid_lists_fall_back() {
    let old = Profile::parse_str(
        r#"
name = "Old"
[region]
x = 0.2
y = 0.7
w = 0.6
h = 0.2
"#,
    )
    .unwrap();
    assert!(old.1.is_empty(), "{:?}", old.1);
    assert_eq!(old.0.region, region());
    assert!(old.0.region.cutouts().is_empty());

    let cutout = Cutout::new(0.2, 0.7, 0.2, 0.1).unwrap();
    let (profile, warnings) = Profile::parse_str(
        r#"
name = "With cutout"
[region]
x = 0.2
y = 0.7
w = 0.6
h = 0.2

[[region.cutouts]]
x = 0.2
y = 0.7
w = 0.2
h = 0.1
"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(profile.region.cutouts(), &[cutout]);
    let toml = profile.to_toml_string().unwrap();
    assert!(toml.contains("cutouts"), "{toml}");
    let (roundtrip, warnings) = Profile::parse_str(&toml).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(roundtrip.region, profile.region);

    let (fallen_back, warnings) = Profile::parse_str(
        r#"
name = "Interior"
[region]
x = 0.2
y = 0.7
w = 0.6
h = 0.2

[[region.cutouts]]
x = 0.4
y = 0.75
w = 0.1
h = 0.1
"#,
    )
    .unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("profile.region: invalid cutouts"),
        "{warnings:?}"
    );
    assert_eq!(fallen_back.region, region());
}

#[test]
fn profile_cutouts_survive_restart_and_duplication() {
    let (_dir, mut controller) = controller();
    let saved = region()
        .with_cutouts(vec![Cutout::new(0.2, 0.7, 0.2, 0.1).unwrap()])
        .unwrap();
    controller.set_region(saved.clone()).unwrap();

    let profile_text = fs::read_to_string(controller.profiles_dir().join("default.toml")).unwrap();
    assert!(profile_text.contains("cutouts"), "{profile_text}");
    let reloaded = SettingsController::load(controller.path());
    assert_eq!(reloaded.config().region, saved);

    let slug = controller
        .duplicate_profile(DEFAULT_PROFILE_SLUG, "Cutout copy")
        .unwrap();
    let store = ProfileStore::new(controller.profiles_dir());
    let (copy, _) = store.load(&slug).unwrap();
    assert_eq!(copy.region, saved);
}

#[test]
fn a_draft_for_another_profile_refuses_to_save() {
    let (_dir, mut controller) = controller();
    controller.create_profile("Game B").unwrap();
    let mut draft = SettingsDraft::new(controller.config());
    controller.select_profile(DEFAULT_PROFILE_SLUG).unwrap();
    draft.edit(|config| config.general.target_language = "en".into());
    assert!(!draft.save(&mut controller));
    assert_eq!(draft.last_error_field(), Some("profile.active"));
    let reloaded = SettingsController::load(controller.path());
    assert_eq!(reloaded.config().general.target_language, "ru");
}

#[test]
fn corrupt_active_profile_falls_back_to_default_without_overwriting() {
    let (_dir, mut controller) = controller();
    controller.update(|config| config.capture.fps = 5).unwrap();
    let profiles = controller.profiles_dir().to_path_buf();
    let broken_path = profiles.join("broken.toml");
    fs::write(&broken_path, "not toml").unwrap();

    let global_path = controller.path().to_path_buf();
    let text = fs::read_to_string(&global_path).unwrap().replace(
        "active_profile = \"default\"",
        "active_profile = \"broken\"",
    );
    fs::write(&global_path, text).unwrap();

    let reloaded = SettingsController::load(&global_path);
    assert_eq!(reloaded.active_profile_slug(), DEFAULT_PROFILE_SLUG);
    assert!(
        reloaded
            .warnings()
            .iter()
            .any(|warning| warning.contains("broken")),
        "{:?}",
        reloaded.warnings()
    );
    assert_eq!(fs::read_to_string(&broken_path).unwrap(), "not toml");
}

#[test]
fn invalid_profile_selection_keeps_the_previous_profile() {
    let (_dir, mut controller) = controller();
    controller.create_profile("Game B").unwrap();
    let before = controller.active_profile_slug().to_owned();
    fs::write(controller.profiles_dir().join("bad.toml"), "not toml").unwrap();
    let error = controller.select_profile("bad").unwrap_err();
    assert!(matches!(error, ConfigError::Parse(_)));
    assert_eq!(controller.active_profile_slug(), before);
}

#[cfg(unix)]
#[test]
fn profile_files_are_owner_only() {
    use std::os::unix::fs::PermissionsExt;

    let (_dir, mut controller) = controller();
    controller.create_profile("Game B").unwrap();
    let dir_mode = fs::metadata(controller.profiles_dir())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(dir_mode, 0o700);
    let file = controller.profiles_dir().join("game-b.toml");
    let file_mode = fs::metadata(file).unwrap().permissions().mode() & 0o777;
    assert_eq!(file_mode, 0o600);
}

#[test]
fn a_migrated_default_profile_switches_to_a_new_game_and_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        r#"
version = 1

[general]
source_language = "ja"
target_language = "en"
game_notes = "glossary"

[region]
x = 0.2
y = 0.7
w = 0.6
h = 0.2

[setup]
region_confirmed = true
languages_confirmed = true

[dialogue]
advance_mode = "manual"
"#,
    )
    .unwrap();

    let mut controller = SettingsController::load(&path);
    let new_slug = controller.create_profile("Game B").unwrap();
    assert_eq!(controller.active_profile_slug(), new_slug);
    assert!(!controller.config().setup.region_confirmed);
    assert!(!controller.config().setup.languages_confirmed);

    let new_region = Region::new(0.1, 0.6, 0.8, 0.3).unwrap();
    controller.set_region(new_region.clone()).unwrap();
    controller.confirm_languages().unwrap();
    controller
        .update(|config| {
            config.general.source_language = SourceLanguage::En;
            config.general.target_language = "de".into();
            config.general.game_notes = "B notes".into();
            config.dialogue.advance_mode = AdvanceMode::Auto;
        })
        .unwrap();
    assert_eq!(controller.config().general.target_language, "de");
    assert_eq!(controller.config().region, new_region);

    controller.select_profile(DEFAULT_PROFILE_SLUG).unwrap();
    assert_eq!(
        controller.config().general.source_language,
        SourceLanguage::Ja
    );
    assert_eq!(controller.config().general.target_language, "en");
    assert_eq!(controller.config().general.game_notes, "glossary");
    assert_eq!(controller.config().region, region());
    assert_eq!(
        controller.config().dialogue.advance_mode,
        AdvanceMode::Manual
    );
    assert!(controller.config().setup.region_confirmed);
}

#[test]
fn renaming_a_synthesized_default_preserves_the_global_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("config.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        r#"
version = 1

[general]
target_language = "en"
game_notes = "kept"

[region]
x = 0.2
y = 0.7
w = 0.6
h = 0.2
"#,
    )
    .unwrap();

    let mut controller = SettingsController::load(&path);
    fs::remove_file(controller.profiles_dir().join("default.toml")).unwrap();
    controller.rename_profile("default", "Renamed").unwrap();

    let store = overglot_settings::ProfileStore::new(controller.profiles_dir());
    let (profile, _) = store.load("default").unwrap();
    assert_eq!(profile.name, "Renamed");
    assert_eq!(profile.general.target_language, "en");
    assert_eq!(profile.general.game_notes, "kept");
    assert_eq!(profile.region, Region::new(0.2, 0.7, 0.6, 0.2).unwrap());
}
