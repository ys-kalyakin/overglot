use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use overglot_core::{OverlayPosition, Region, SecretString};

use crate::{
    CONFIG_VERSION, Config, ConfigError, LEGACY_CONFIG_VERSION,
    credentials::{ResolvedCredential, resolve_credential},
    paths::default_config_path,
    profile::{DEFAULT_PROFILE_SLUG, Profile, ProfileStore, ProfileSummary},
};

/// Owns the merged configuration and persists only validated changes. The
/// global document keeps the machine-wide settings and the defaults for new
/// profiles; the active profile file keeps the game-specific values.
pub struct SettingsController {
    path: PathBuf,
    profiles: ProfileStore,
    global: Config,
    profile: Profile,
    config: Config,
    warnings: Vec<String>,
    last_error: Option<String>,
}

impl SettingsController {
    pub fn load_default() -> Self {
        Self::load(default_config_path())
    }

    pub fn load(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let profiles = ProfileStore::new(profiles_dir(&path));
        let loaded = Config::load(&path);
        let mut warnings = loaded.warnings;
        let mut global = loaded.config;

        if global.version == LEGACY_CONFIG_VERSION
            && path.is_file()
            && let Err(error) = migrate_legacy(&path, &profiles, &mut global)
        {
            warnings.push(format!(
                "profile migration: {error}; it will be retried on the next start"
            ));
        }

        let (profile, active_slug) = load_active_profile(&profiles, &global, &mut warnings);
        global.active_profile = active_slug;
        let config = merged(&global, &profile);
        Self {
            path,
            profiles,
            global,
            profile,
            config,
            warnings,
            last_error: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn profiles_dir(&self) -> &Path {
        self.profiles.dir()
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The active profile's stored position override, if it has one.
    pub fn active_profile_overlay_position(&self) -> Option<OverlayPosition> {
        self.profile.position
    }

    /// The global `[overlay]` position used by profiles without an override.
    pub fn global_overlay_position(&self) -> OverlayPosition {
        self.global.overlay.position
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn active_profile_slug(&self) -> &str {
        &self.global.active_profile
    }

    pub fn active_profile_name(&self) -> &str {
        &self.profile.name
    }

    pub fn profile_summaries(&self) -> Vec<ProfileSummary> {
        let active = self.global.active_profile.as_str();
        self.profiles
            .list()
            .into_iter()
            .map(|mut summary| {
                summary.active = summary.slug == active;
                summary
            })
            .collect()
    }

    /// Applies an edit and saves it only when the whole config validates.
    /// Profile-owned fields go to the active profile file; global fields go to
    /// the global file. The global file keeps its own values for the profile
    /// fields as defaults for new profiles.
    pub fn update(&mut self, edit: impl FnOnce(&mut Config)) -> Result<(), ConfigError> {
        let result = self.try_update(edit);
        if let Err(error) = &result {
            self.last_error = Some(error.to_string());
        }
        result
    }

    fn try_update(&mut self, edit: impl FnOnce(&mut Config)) -> Result<(), ConfigError> {
        let mut candidate = self.config.clone();
        edit(&mut candidate);
        candidate.validate()?;

        let position = if candidate.overlay.position == self.global.overlay.position
            && self.profile.position.is_none()
        {
            None
        } else {
            Some(candidate.overlay.position)
        };
        let profile_candidate = Profile {
            name: self.profile.name.clone(),
            general: candidate.general.clone(),
            region: candidate.region.clone(),
            setup: candidate.setup.clone(),
            advance_mode: candidate.dialogue.advance_mode,
            text_reveal: candidate.dialogue.text_reveal,
            static_content_idle: candidate.dialogue.static_content_idle,
            filter_patterns: candidate.pipeline.filter_patterns.clone(),
            position,
            overlay_mode: candidate.overlay.mode,
            in_place_grouping: Some(candidate.overlay.in_place_grouping),
            ocr_enhance_contrast: candidate.ocr.enhance_contrast,
        };
        profile_candidate.validate()?;

        let mut global_candidate = candidate.clone();
        global_candidate.version = CONFIG_VERSION;
        global_candidate.active_profile = self.global.active_profile.clone();
        global_candidate.general = self.global.general.clone();
        global_candidate.region = self.global.region.clone();
        global_candidate.setup = self.global.setup.clone();
        global_candidate.dialogue.advance_mode = self.global.dialogue.advance_mode;
        global_candidate.dialogue.text_reveal = self.global.dialogue.text_reveal;
        global_candidate.dialogue.static_content_idle = self.global.dialogue.static_content_idle;
        global_candidate.pipeline.filter_patterns = self.global.pipeline.filter_patterns.clone();
        global_candidate.overlay.position = self.global.overlay.position;
        global_candidate.overlay.mode = self.global.overlay.mode;
        global_candidate.overlay.in_place_grouping = self.global.overlay.in_place_grouping;
        global_candidate.ocr.enhance_contrast = self.global.ocr.enhance_contrast;
        global_candidate.validate()?;

        self.profiles
            .save(&self.global.active_profile, &profile_candidate)?;
        global_candidate.save(&self.path)?;
        self.global = global_candidate;
        self.profile = profile_candidate;
        self.config = merged(&self.global, &self.profile);
        self.last_error = None;
        Ok(())
    }

    /// Saves the picker result into the active profile and marks the region as
    /// confirmed there.
    pub fn set_region(&mut self, region: Region) -> Result<(), ConfigError> {
        self.update(|config| {
            config.region = region;
            config.setup.region_confirmed = true;
        })
    }

    /// Marks the active profile's language pair as reviewed.
    pub fn confirm_languages(&mut self) -> Result<(), ConfigError> {
        self.update(|config| config.setup.languages_confirmed = true)
    }

    /// Saves a positioning result into the active profile.
    pub fn set_overlay_position(
        &mut self,
        position: overglot_core::OverlayPosition,
    ) -> Result<(), ConfigError> {
        self.update(|config| config.overlay.position = position)
    }

    /// Removes the active profile's position override so the global position
    /// applies again, including after a restart.
    pub fn clear_overlay_position_override(&mut self) -> Result<(), ConfigError> {
        let mut profile = self.profile.clone();
        profile.position = None;
        profile.validate()?;
        self.profiles.save(&self.global.active_profile, &profile)?;
        self.profile = profile;
        self.config = merged(&self.global, &self.profile);
        self.last_error = None;
        Ok(())
    }

    pub fn set_restore_token(&mut self, token: Option<SecretString>) -> Result<(), ConfigError> {
        self.update(|config| config.capture.restore_token = token)
    }

    pub fn clear_restore_token(&mut self) -> Result<(), ConfigError> {
        self.set_restore_token(None)
    }

    pub fn set_api_key(&mut self, key: Option<SecretString>) -> Result<(), ConfigError> {
        self.update(|config| config.translation.openai.api_key = key)
    }

    pub fn resolved_credential(&self) -> Option<ResolvedCredential> {
        resolve_credential(self.config.translation.openai.api_key.as_ref())
    }

    pub fn resolve_profile(&self, name_or_slug: &str) -> Result<String, ConfigError> {
        self.profiles.resolve(name_or_slug)
    }

    /// Selects a profile, persists the selection, and reloads the merged
    /// configuration. The previous profile stays active if the target is
    /// missing, invalid, or cannot be written.
    pub fn select_profile(&mut self, name_or_slug: &str) -> Result<(), ConfigError> {
        let slug = self.profiles.resolve(name_or_slug)?;
        let (profile, profile_warnings) = if slug == DEFAULT_PROFILE_SLUG
            && !self.profiles.path_for(DEFAULT_PROFILE_SLUG).is_file()
        {
            (
                Profile::from_config(&self.global, "Default", true),
                Vec::new(),
            )
        } else {
            self.profiles.load(&slug)?
        };
        profile.validate()?;

        let mut global_candidate = self.global.clone();
        global_candidate.version = CONFIG_VERSION;
        global_candidate.active_profile = slug;
        global_candidate.validate()?;
        global_candidate.save(&self.path)?;

        self.global = global_candidate;
        self.profile = profile;
        self.config = merged(&self.global, &self.profile);
        self.warnings.extend(profile_warnings);
        self.last_error = None;
        Ok(())
    }

    pub fn create_profile(&mut self, name: &str) -> Result<String, ConfigError> {
        let profile = Profile::from_config(&self.global, name, false);
        let slug = self.profiles.create(profile)?;
        self.select_profile(&slug)?;
        Ok(slug)
    }

    pub fn duplicate_profile(&mut self, source: &str, name: &str) -> Result<String, ConfigError> {
        let source_slug = self.profiles.resolve(source)?;
        let mut profile = self.profile_for_edit(&source_slug)?;
        profile.name = name.to_owned();
        let slug = self.profiles.create(profile)?;
        self.select_profile(&slug)?;
        Ok(slug)
    }

    pub fn rename_profile(
        &mut self,
        name_or_slug: &str,
        new_name: &str,
    ) -> Result<(), ConfigError> {
        let slug = self.profiles.resolve(name_or_slug)?;
        let mut profile = self.profile_for_edit(&slug)?;
        profile.name = new_name.to_owned();
        self.profiles.save_with_name(&slug, &profile)?;
        if slug == self.global.active_profile {
            self.profile = profile;
            self.config = merged(&self.global, &self.profile);
        }
        self.last_error = None;
        Ok(())
    }

    /// Loads a profile for editing. A missing default profile is synthesized
    /// from the global defaults so renaming or duplicating it preserves them
    /// even before the first save creates the file.
    fn profile_for_edit(&self, slug: &str) -> Result<Profile, ConfigError> {
        if slug == DEFAULT_PROFILE_SLUG && !self.profiles.path_for(DEFAULT_PROFILE_SLUG).is_file() {
            Ok(Profile::from_config(&self.global, "Default", true))
        } else {
            self.profiles.load(slug).map(|(profile, _)| profile)
        }
    }

    pub fn delete_profile(&mut self, name_or_slug: &str) -> Result<(), ConfigError> {
        let slug = self.profiles.resolve(name_or_slug)?;
        self.profiles.delete(&slug)?;
        if slug == self.global.active_profile {
            self.select_profile(DEFAULT_PROFILE_SLUG)?;
        }
        self.last_error = None;
        Ok(())
    }

    pub fn reload(&mut self) {
        let reloaded = Self::load(self.path.clone());
        self.profiles = reloaded.profiles;
        self.global = reloaded.global;
        self.profile = reloaded.profile;
        self.config = reloaded.config;
        self.warnings = reloaded.warnings;
        self.last_error = None;
    }
}

fn profiles_dir(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("profiles")
}

fn backup_path(config_path: &Path) -> PathBuf {
    let name = config_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("config.toml");
    config_path.with_file_name(format!("{name}.v1.bak"))
}

#[cfg(unix)]
fn restrict_file(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_file(_path: &Path) {}

fn migrate_legacy(
    path: &Path,
    profiles: &ProfileStore,
    global: &mut Config,
) -> Result<(), ConfigError> {
    if path.is_file() {
        let backup = backup_path(path);
        fs::copy(path, &backup).map_err(ConfigError::Io)?;
        restrict_file(&backup);
    }
    if !profiles.path_for(DEFAULT_PROFILE_SLUG).is_file() {
        let profile = Profile::from_config(global, "Default", true);
        profiles.save(DEFAULT_PROFILE_SLUG, &profile)?;
    }
    global.version = CONFIG_VERSION;
    global.active_profile = DEFAULT_PROFILE_SLUG.to_owned();
    global.save(path)
}

fn default_profile(profiles: &ProfileStore, global: &Config) -> (Profile, Vec<String>) {
    if profiles.path_for(DEFAULT_PROFILE_SLUG).is_file() {
        profiles.load(DEFAULT_PROFILE_SLUG).unwrap_or_else(|error| {
            (
                Profile::from_config(global, "Default", true),
                vec![format!("profile `default`: {error}; using defaults")],
            )
        })
    } else {
        (Profile::from_config(global, "Default", true), Vec::new())
    }
}

fn load_active_profile(
    profiles: &ProfileStore,
    global: &Config,
    warnings: &mut Vec<String>,
) -> (Profile, String) {
    let requested = global.active_profile.clone();
    if requested == DEFAULT_PROFILE_SLUG {
        let (profile, profile_warnings) = default_profile(profiles, global);
        warnings.extend(profile_warnings);
        return (profile, DEFAULT_PROFILE_SLUG.to_owned());
    }
    match profiles.load(&requested) {
        Ok((profile, profile_warnings)) => {
            warnings.extend(profile_warnings);
            (profile, requested)
        }
        Err(error) => {
            warnings.push(format!("profile `{requested}`: {error}; using default"));
            let (profile, profile_warnings) = default_profile(profiles, global);
            warnings.extend(profile_warnings);
            (profile, DEFAULT_PROFILE_SLUG.to_owned())
        }
    }
}

fn merged(global: &Config, profile: &Profile) -> Config {
    let mut config = global.clone();
    profile.apply_to(&mut config);
    config.active_profile = global.active_profile.clone();
    config
}

/// How long the settings window waits after the last edit before writing.
pub const AUTO_SAVE_DELAY: Duration = Duration::from_millis(500);

/// A working copy of the config for the settings window. Edits are live in
/// the UI but are written only after they validate and the auto-save delay has
/// elapsed.
pub struct SettingsDraft {
    draft: Config,
    profile_slug: String,
    dirty: bool,
    last_edit: Option<Instant>,
    last_error: Option<ConfigError>,
}

impl SettingsDraft {
    pub fn new(config: &Config) -> Self {
        Self {
            draft: config.clone(),
            profile_slug: config.active_profile.clone(),
            dirty: false,
            last_edit: None,
            last_error: None,
        }
    }

    pub fn config(&self) -> &Config {
        &self.draft
    }

    pub fn profile_slug(&self) -> &str {
        &self.profile_slug
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn last_error(&self) -> Option<&ConfigError> {
        self.last_error.as_ref()
    }

    pub fn last_error_message(&self) -> Option<String> {
        self.last_error.as_ref().map(ToString::to_string)
    }

    pub fn last_error_field(&self) -> Option<&'static str> {
        match self.last_error.as_ref()? {
            ConfigError::InvalidValue { field, .. } => Some(field),
            _ => None,
        }
    }

    pub fn edit<R>(&mut self, edit: impl FnOnce(&mut Config) -> R) -> R {
        let result = edit(&mut self.draft);
        self.mark_edited();
        result
    }

    /// Marks the draft dirty only when the widget reports a change.
    pub fn edit_if_changed(&mut self, edit: impl FnOnce(&mut Config) -> bool) -> bool {
        let changed = edit(&mut self.draft);
        if changed {
            self.mark_edited();
        }
        changed
    }

    pub fn mark_edited(&mut self) {
        self.dirty = true;
        self.last_edit = Some(Instant::now());
        self.last_error = None;
    }

    pub fn is_due(&self, now: Instant) -> bool {
        self.dirty
            && self
                .last_edit
                .is_some_and(|edited| now.duration_since(edited) >= AUTO_SAVE_DELAY)
    }

    /// Saves the draft if it validates. Returns true when the file was written.
    ///
    /// The capture restore token is owned by the runtime, not by the settings
    /// window, so it is refreshed from disk before saving. This prevents a
    /// token stored after the window loaded from being overwritten. A draft
    /// loaded for a different active profile is refused instead of overwriting
    /// the newly selected profile.
    pub fn save(&mut self, controller: &mut SettingsController) -> bool {
        controller.reload();
        if controller.active_profile_slug() != self.profile_slug {
            self.last_error = Some(ConfigError::InvalidValue {
                field: "profile.active",
                message: "the active profile changed; reload the settings window".into(),
            });
            return false;
        }
        self.draft.capture.restore_token = controller.config().capture.restore_token.clone();
        match controller.update(|config| *config = self.draft.clone()) {
            Ok(()) => {
                self.profile_slug = controller.active_profile_slug().to_owned();
                self.dirty = false;
                self.last_edit = None;
                self.last_error = None;
                true
            }
            Err(error) => {
                self.last_error = Some(error);
                false
            }
        }
    }

    /// Saves when the auto-save delay has elapsed. Returns true when written.
    pub fn auto_save(&mut self, controller: &mut SettingsController, now: Instant) -> bool {
        if self.is_due(now) {
            self.save(controller)
        } else {
            false
        }
    }

    pub fn revert(&mut self, controller: &SettingsController) {
        self.draft = controller.config().clone();
        self.profile_slug = controller.config().active_profile.clone();
        self.dirty = false;
        self.last_edit = None;
        self.last_error = None;
    }

    /// Copies a region saved by the runtime picker into the draft without
    /// touching unrelated unsaved edits or marking a clean draft dirty.
    pub fn apply_saved_region(&mut self, region: Region) {
        self.draft.region = region;
        self.draft.setup.region_confirmed = true;
    }

    /// Copies a position saved by the runtime positioner into the draft.
    pub fn apply_saved_position(&mut self, position: overglot_core::OverlayPosition) {
        self.draft.overlay.position = position;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use overglot_core::TextRevealMode;

    fn controller() -> (tempfile::TempDir, SettingsController) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overglot").join("config.toml");
        (dir, SettingsController::load(path))
    }

    fn controller_with_global(
        position: overglot_core::OverlayPosition,
    ) -> (tempfile::TempDir, SettingsController) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overglot").join("config.toml");
        let mut global = Config::default();
        global.overlay.position = position;
        global.save(&path).unwrap();
        (dir, SettingsController::load(path))
    }

    #[test]
    fn valid_changes_persist_across_reload() {
        let (_dir, mut controller) = controller();
        controller
            .update(|config| {
                config.general.target_language = "en".into();
                config.capture.fps = 6;
            })
            .expect("saved");
        let reloaded = SettingsController::load(controller.path());
        assert_eq!(reloaded.config().general.target_language, "en");
        assert_eq!(reloaded.config().capture.fps, 6);
    }

    #[test]
    fn invalid_changes_keep_the_old_config_and_file() {
        let (_dir, mut controller) = controller();
        controller.update(|config| config.capture.fps = 6).unwrap();
        let before = controller.config().clone();
        let error = controller
            .update(|config| config.capture.fps = 0)
            .expect_err("invalid fps");
        assert!(matches!(error, ConfigError::InvalidValue { .. }));
        assert_eq!(controller.config(), &before);
        assert!(controller.last_error().is_some());

        let reloaded = SettingsController::load(controller.path());
        assert_eq!(reloaded.config().capture.fps, 6);
    }

    #[test]
    fn region_confirmation_and_token_are_persisted() {
        let (_dir, mut controller) = controller();
        let region = Region::new(0.1, 0.2, 0.5, 0.4).unwrap();
        controller.set_region(region.clone()).expect("region");
        controller
            .set_restore_token(Some(SecretString::new("token-1")))
            .expect("token");
        controller.confirm_languages().expect("languages");

        let reloaded = SettingsController::load(controller.path());
        assert_eq!(reloaded.config().region, region);
        assert!(reloaded.config().setup.region_confirmed);
        assert!(reloaded.config().setup.languages_confirmed);
        assert_eq!(
            reloaded
                .config()
                .capture
                .restore_token
                .as_ref()
                .map(SecretString::expose),
            Some("token-1")
        );
    }

    #[test]
    fn credentials_use_environment_precedence() {
        let (_dir, mut controller) = controller();
        controller
            .set_api_key(Some(SecretString::new("sk-config-1234")))
            .unwrap();
        let resolved = controller.resolved_credential().expect("credential");
        // The test environment may not have DEEPSEEK_API_KEY; when it does, the
        // environment source must win.
        if std::env::var(crate::DEEPSEEK_API_KEY_ENV).is_ok() {
            assert_eq!(resolved.source(), crate::CredentialSource::Environment);
        } else {
            assert_eq!(resolved.source(), crate::CredentialSource::Config);
        }
    }

    #[test]
    fn text_reveal_is_saved_in_the_active_profile_not_the_global_default() {
        let (_dir, mut controller) = controller();
        controller
            .update(|config| config.dialogue.text_reveal = TextRevealMode::Instant)
            .unwrap();

        let store = ProfileStore::new(controller.profiles_dir());
        let (profile, warnings) = store.load(DEFAULT_PROFILE_SLUG).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(profile.text_reveal, TextRevealMode::Instant);

        let global = Config::load(controller.path()).config;
        assert_eq!(global.dialogue.text_reveal, TextRevealMode::Typewriter);

        let reloaded = SettingsController::load(controller.path());
        assert_eq!(
            reloaded.config().dialogue.text_reveal,
            TextRevealMode::Instant
        );
    }

    #[test]
    fn duplicate_profile_copies_text_reveal() {
        let (_dir, mut controller) = controller();
        controller
            .update(|config| config.dialogue.text_reveal = TextRevealMode::Instant)
            .unwrap();
        let slug = controller
            .duplicate_profile(DEFAULT_PROFILE_SLUG, "Instant copy")
            .unwrap();
        let (profile, _) = controller.profiles.load(&slug).unwrap();
        assert_eq!(profile.text_reveal, TextRevealMode::Instant);
    }

    #[test]
    fn rename_profile_preserves_text_reveal() {
        let (_dir, mut controller) = controller();
        controller
            .update(|config| config.dialogue.text_reveal = TextRevealMode::Instant)
            .unwrap();
        controller
            .rename_profile(DEFAULT_PROFILE_SLUG, "Renamed")
            .unwrap();
        let (profile, _) = controller.profiles.load(DEFAULT_PROFILE_SLUG).unwrap();
        assert_eq!(profile.text_reveal, TextRevealMode::Instant);
    }

    #[test]
    fn new_profile_uses_the_global_text_reveal_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overglot").join("config.toml");
        let mut global = Config::default();
        global.dialogue.text_reveal = TextRevealMode::Instant;
        global.save(&path).unwrap();

        let mut controller = SettingsController::load(&path);
        let slug = controller.create_profile("New game").unwrap();
        let (profile, _) = controller.profiles.load(&slug).unwrap();
        assert_eq!(profile.text_reveal, TextRevealMode::Instant);
    }

    #[test]
    fn idle_mode_is_saved_in_the_active_profile_not_the_global_default() {
        let (_dir, mut controller) = controller();
        controller
            .update(|config| config.dialogue.static_content_idle = false)
            .unwrap();

        let store = ProfileStore::new(controller.profiles_dir());
        let (profile, warnings) = store.load(DEFAULT_PROFILE_SLUG).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(!profile.static_content_idle);

        let global = Config::load(controller.path()).config;
        assert!(global.dialogue.static_content_idle);

        let reloaded = SettingsController::load(controller.path());
        assert!(!reloaded.config().dialogue.static_content_idle);
    }

    #[test]
    fn ocr_contrast_is_saved_in_the_active_profile_not_the_global_default() {
        let (_dir, mut controller) = controller();
        controller
            .update(|config| config.ocr.enhance_contrast = true)
            .unwrap();

        let store = ProfileStore::new(controller.profiles_dir());
        let (profile, warnings) = store.load(DEFAULT_PROFILE_SLUG).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(profile.ocr_enhance_contrast);

        let global = Config::load(controller.path()).config;
        assert!(!global.ocr.enhance_contrast);

        let reloaded = SettingsController::load(controller.path());
        assert!(reloaded.config().ocr.enhance_contrast);
    }

    #[test]
    fn duplicate_profile_copies_ocr_contrast() {
        let (_dir, mut controller) = controller();
        controller
            .update(|config| config.ocr.enhance_contrast = true)
            .unwrap();
        let slug = controller
            .duplicate_profile(DEFAULT_PROFILE_SLUG, "Contrast copy")
            .unwrap();
        let (profile, _) = controller.profiles.load(&slug).unwrap();
        assert!(profile.ocr_enhance_contrast);
    }

    #[test]
    fn new_profile_uses_the_global_ocr_contrast_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overglot").join("config.toml");
        let mut global = Config::default();
        global.ocr.enhance_contrast = true;
        global.save(&path).unwrap();

        let mut controller = SettingsController::load(&path);
        let slug = controller.create_profile("New game").unwrap();
        let (profile, _) = controller.profiles.load(&slug).unwrap();
        assert!(profile.ocr_enhance_contrast);
    }

    #[test]
    fn selecting_a_profile_restores_its_ocr_contrast() {
        let (_dir, mut controller) = controller();
        controller
            .update(|config| config.ocr.enhance_contrast = true)
            .unwrap();
        let other = controller.create_profile("Plain").unwrap();
        controller.select_profile(DEFAULT_PROFILE_SLUG).unwrap();
        assert!(controller.config().ocr.enhance_contrast);
        controller.select_profile(&other).unwrap();
        assert!(!controller.config().ocr.enhance_contrast);
    }

    #[test]
    fn duplicate_profile_copies_the_idle_mode() {
        let (_dir, mut controller) = controller();
        controller
            .update(|config| config.dialogue.static_content_idle = true)
            .unwrap();
        let slug = controller
            .duplicate_profile(DEFAULT_PROFILE_SLUG, "Idle copy")
            .unwrap();
        let (profile, _) = controller.profiles.load(&slug).unwrap();
        assert!(profile.static_content_idle);
    }

    #[test]
    fn rename_profile_preserves_the_idle_mode() {
        let (_dir, mut controller) = controller();
        controller
            .update(|config| config.dialogue.static_content_idle = true)
            .unwrap();
        controller
            .rename_profile(DEFAULT_PROFILE_SLUG, "Renamed")
            .unwrap();
        let (profile, _) = controller.profiles.load(DEFAULT_PROFILE_SLUG).unwrap();
        assert!(profile.static_content_idle);
    }

    #[test]
    fn overlay_position_is_saved_in_the_active_profile_not_the_global_default() {
        use overglot_core::{ManualPosition, OverlayPlacement, OverlayPosition};

        let (_dir, mut controller) = controller();
        let position = OverlayPosition {
            placement: OverlayPlacement::Manual,
            gap_px: 40,
            manual: Some(ManualPosition { x: 320, y: 640 }),
        };
        controller.set_overlay_position(position).unwrap();

        let store = ProfileStore::new(controller.profiles_dir());
        let (profile, warnings) = store.load(DEFAULT_PROFILE_SLUG).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(profile.position, Some(position));

        let global = Config::load(controller.path()).config;
        assert_eq!(global.overlay.position, OverlayPosition::default());

        let reloaded = SettingsController::load(controller.path());
        assert_eq!(reloaded.config().overlay.position, position);
    }

    #[test]
    fn overlay_mode_is_saved_in_the_active_profile_not_the_global_default() {
        use overglot_core::OverlayMode;

        let (_dir, mut controller) = controller();
        controller
            .update(|config| config.overlay.mode = OverlayMode::InPlace)
            .unwrap();

        let store = ProfileStore::new(controller.profiles_dir());
        let (profile, warnings) = store.load(DEFAULT_PROFILE_SLUG).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(profile.overlay_mode, OverlayMode::InPlace);

        let global = Config::load(controller.path()).config;
        assert_eq!(global.overlay.mode, OverlayMode::Panel);

        let reloaded = SettingsController::load(controller.path());
        assert_eq!(reloaded.config().overlay.mode, OverlayMode::InPlace);
    }

    #[test]
    fn in_place_grouping_is_saved_in_the_active_profile_not_the_global_default() {
        use overglot_core::InPlaceGrouping;

        let (_dir, mut controller) = controller();
        controller
            .update(|config| config.overlay.in_place_grouping = InPlaceGrouping::Nearby)
            .unwrap();

        let store = ProfileStore::new(controller.profiles_dir());
        let (profile, warnings) = store.load(DEFAULT_PROFILE_SLUG).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(profile.in_place_grouping, Some(InPlaceGrouping::Nearby));

        let global = Config::load(controller.path()).config;
        assert_eq!(
            global.overlay.in_place_grouping,
            InPlaceGrouping::Background
        );

        let reloaded = SettingsController::load(controller.path());
        assert_eq!(
            reloaded.config().overlay.in_place_grouping,
            InPlaceGrouping::Nearby
        );
    }

    #[test]
    fn selecting_a_profile_restores_its_in_place_grouping() {
        use overglot_core::InPlaceGrouping;

        let (_dir, mut controller) = controller();
        controller
            .update(|config| config.overlay.in_place_grouping = InPlaceGrouping::Nearby)
            .unwrap();
        let slug = controller.create_profile("Second").unwrap();
        controller
            .update(|config| config.overlay.in_place_grouping = InPlaceGrouping::Background)
            .unwrap();

        controller.select_profile(DEFAULT_PROFILE_SLUG).unwrap();
        assert_eq!(
            controller.config().overlay.in_place_grouping,
            InPlaceGrouping::Nearby
        );
        controller.select_profile(&slug).unwrap();
        assert_eq!(
            controller.config().overlay.in_place_grouping,
            InPlaceGrouping::Background
        );
    }

    #[test]
    fn an_unchanged_overlay_position_stays_absent_from_an_older_profile() {
        let (_dir, mut controller) = controller();
        let mut older = controller.profile.clone();
        older.position = None;
        controller
            .profiles
            .save(DEFAULT_PROFILE_SLUG, &older)
            .unwrap();
        controller.reload();
        controller
            .update(|config| config.overlay.style.font_size = 30.0)
            .unwrap();
        let store = ProfileStore::new(controller.profiles_dir());
        let (profile, _) = store.load(DEFAULT_PROFILE_SLUG).unwrap();
        assert_eq!(profile.position, None);
    }

    #[test]
    fn selecting_a_profile_restores_its_overlay_position() {
        use overglot_core::{ManualPosition, OverlayPlacement, OverlayPosition};

        let (_dir, mut controller) = controller();
        let first = OverlayPosition {
            placement: OverlayPlacement::Overlay,
            gap_px: 24,
            manual: None,
        };
        controller.set_overlay_position(first).unwrap();
        let slug = controller.create_profile("Second").unwrap();
        let second = OverlayPosition {
            placement: OverlayPlacement::Manual,
            gap_px: 40,
            manual: Some(ManualPosition { x: 320, y: 640 }),
        };
        controller.set_overlay_position(second).unwrap();

        controller.select_profile(DEFAULT_PROFILE_SLUG).unwrap();
        assert_eq!(controller.config().overlay.position, first);
        controller.select_profile(&slug).unwrap();
        assert_eq!(controller.config().overlay.position, second);
    }

    #[test]
    fn duplicate_profile_copies_the_overlay_position() {
        use overglot_core::{ManualPosition, OverlayPlacement, OverlayPosition};

        let (_dir, mut controller) = controller();
        let position = OverlayPosition {
            placement: OverlayPlacement::Manual,
            gap_px: 40,
            manual: Some(ManualPosition { x: 320, y: 640 }),
        };
        controller.set_overlay_position(position).unwrap();
        let slug = controller
            .duplicate_profile(DEFAULT_PROFILE_SLUG, "Position copy")
            .unwrap();
        let (profile, _) = controller.profiles.load(&slug).unwrap();
        assert_eq!(profile.position, Some(position));
    }

    #[test]
    fn overlay_position_sources_are_exposed_separately() {
        use overglot_core::{ManualPosition, OverlayPlacement, OverlayPosition};

        let (_dir, mut controller) = controller();
        let profile_position = OverlayPosition {
            placement: OverlayPlacement::Manual,
            gap_px: 40,
            manual: Some(ManualPosition { x: 320, y: 640 }),
        };
        controller.set_overlay_position(profile_position).unwrap();

        assert_eq!(
            controller.active_profile_overlay_position(),
            Some(profile_position)
        );
        assert_eq!(
            controller.global_overlay_position(),
            OverlayPosition::default()
        );
    }

    #[test]
    fn clearing_the_profile_position_falls_back_to_global_defaults() {
        use overglot_core::{ManualPosition, OverlayPlacement, OverlayPosition};

        let global = OverlayPosition {
            placement: OverlayPlacement::Above,
            gap_px: 40,
            manual: None,
        };
        let (_dir, mut controller) = controller_with_global(global);
        let manual = OverlayPosition {
            placement: OverlayPlacement::Manual,
            gap_px: 24,
            manual: Some(ManualPosition { x: 320, y: 640 }),
        };
        controller.set_overlay_position(manual).unwrap();
        assert_eq!(controller.config().overlay.position, manual);

        controller.clear_overlay_position_override().unwrap();

        assert_eq!(controller.active_profile_overlay_position(), None);
        assert_eq!(controller.global_overlay_position(), global);
        assert_eq!(controller.config().overlay.position, global);
        let reloaded = SettingsController::load(controller.path());
        assert_eq!(reloaded.config().overlay.position, global);
    }

    #[test]
    fn clearing_the_profile_position_preserves_in_place_mode() {
        use overglot_core::{OverlayMode, OverlayPosition};

        let (_dir, mut controller) = controller_with_global(OverlayPosition::default());
        controller
            .update(|config| config.overlay.mode = OverlayMode::InPlace)
            .unwrap();
        controller
            .set_overlay_position(OverlayPosition::default())
            .unwrap();

        controller.clear_overlay_position_override().unwrap();

        assert_eq!(controller.active_profile_overlay_position(), None);
        assert_eq!(controller.config().overlay.mode, OverlayMode::InPlace);
        let reloaded = SettingsController::load(controller.path());
        assert_eq!(reloaded.config().overlay.mode, OverlayMode::InPlace);
    }

    #[test]
    fn clearing_the_profile_position_preserves_other_fields_and_profiles() {
        use overglot_core::{ManualPosition, OverlayPlacement, OverlayPosition, Region};

        let global = OverlayPosition {
            placement: OverlayPlacement::Above,
            gap_px: 40,
            manual: None,
        };
        let (_dir, mut controller) = controller_with_global(global);
        let region = Region::new(0.2, 0.7, 0.6, 0.2).unwrap();
        controller
            .update(|config| {
                config.general.target_language = "de".into();
                config.region = region.clone();
                config.overlay.style.font_size = 40.0;
            })
            .unwrap();
        controller
            .set_overlay_position(OverlayPosition {
                placement: OverlayPlacement::Manual,
                gap_px: 24,
                manual: Some(ManualPosition { x: 320, y: 640 }),
            })
            .unwrap();

        let second_slug = controller.create_profile("Second").unwrap();
        let second_position = OverlayPosition {
            placement: OverlayPlacement::Overlay,
            gap_px: 16,
            manual: None,
        };
        controller.set_overlay_position(second_position).unwrap();
        controller.select_profile(DEFAULT_PROFILE_SLUG).unwrap();

        controller.clear_overlay_position_override().unwrap();

        assert_eq!(controller.config().general.target_language, "de");
        assert_eq!(controller.config().region, region);
        assert_eq!(controller.config().overlay.style.font_size, 40.0);
        assert_eq!(controller.active_profile_overlay_position(), None);

        controller.select_profile(&second_slug).unwrap();
        assert_eq!(
            controller.active_profile_overlay_position(),
            Some(second_position)
        );
    }

    #[test]
    fn a_global_position_change_applies_after_clearing_the_override() {
        use overglot_core::{ManualPosition, OverlayPlacement, OverlayPosition};

        let global = OverlayPosition {
            placement: OverlayPlacement::Above,
            gap_px: 40,
            manual: None,
        };
        let (dir, mut controller) = controller_with_global(global);
        controller
            .set_overlay_position(OverlayPosition {
                placement: OverlayPlacement::Manual,
                gap_px: 24,
                manual: Some(ManualPosition { x: 320, y: 640 }),
            })
            .unwrap();
        controller.clear_overlay_position_override().unwrap();

        let path = dir.path().join("overglot").join("config.toml");
        let mut loaded = Config::load(&path).config;
        loaded.overlay.position = OverlayPosition {
            placement: OverlayPlacement::Overlay,
            gap_px: 12,
            manual: None,
        };
        loaded.save(&path).unwrap();
        controller.reload();

        assert_eq!(
            controller.config().overlay.position.placement,
            OverlayPlacement::Overlay
        );
        assert_eq!(controller.config().overlay.position.gap_px, 12);
    }

    #[test]
    fn clearing_then_saving_an_unrelated_edit_keeps_the_global_position() {
        use overglot_core::{ManualPosition, OverlayPlacement, OverlayPosition};

        let global = OverlayPosition {
            placement: OverlayPlacement::Above,
            gap_px: 40,
            manual: None,
        };
        let (_dir, mut controller) = controller_with_global(global);
        controller
            .set_overlay_position(OverlayPosition {
                placement: OverlayPlacement::Manual,
                gap_px: 24,
                manual: Some(ManualPosition { x: 320, y: 640 }),
            })
            .unwrap();
        controller.clear_overlay_position_override().unwrap();

        let mut draft = SettingsDraft::new(controller.config());
        draft.edit(|config| config.overlay.style.font_size = 40.0);
        assert!(draft.save(&mut controller));

        assert_eq!(controller.active_profile_overlay_position(), None);
        assert_eq!(controller.config().overlay.position, global);
    }

    #[test]
    fn switching_from_manual_to_above_saves_the_profile_and_survives_reload() {
        use overglot_core::{ManualPosition, OverlayPlacement, OverlayPosition};

        let (_dir, mut controller) = controller();
        let manual = OverlayPosition {
            placement: OverlayPlacement::Manual,
            gap_px: 24,
            manual: Some(ManualPosition { x: 320, y: 640 }),
        };
        controller.set_overlay_position(manual).unwrap();
        let mut draft = SettingsDraft::new(controller.config());
        draft.edit(|config| config.overlay.position.placement = OverlayPlacement::Above);
        assert!(draft.save(&mut controller));

        let saved = controller.active_profile_overlay_position().unwrap();
        assert_eq!(saved.placement, OverlayPlacement::Above);
        assert_eq!(saved.manual, manual.manual);
        let reloaded = SettingsController::load(controller.path());
        assert_eq!(
            reloaded.config().overlay.position.placement,
            OverlayPlacement::Above
        );
    }

    #[test]
    fn new_profile_uses_the_global_position_defaults_without_manual_coordinates() {
        use overglot_core::{ManualPosition, OverlayPlacement, OverlayPosition};

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overglot").join("config.toml");
        let mut global = Config::default();
        global.overlay.position = OverlayPosition {
            placement: OverlayPlacement::Above,
            gap_px: 40,
            manual: Some(ManualPosition { x: 100, y: 200 }),
        };
        global.save(&path).unwrap();

        let mut controller = SettingsController::load(&path);
        let slug = controller.create_profile("New game").unwrap();
        let (profile, _) = controller.profiles.load(&slug).unwrap();
        assert_eq!(
            profile.position,
            Some(OverlayPosition {
                placement: OverlayPlacement::Above,
                gap_px: 40,
                manual: None,
            })
        );
    }

    #[test]
    fn new_profile_uses_the_global_idle_mode_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overglot").join("config.toml");
        let mut global = Config::default();
        global.dialogue.static_content_idle = true;
        global.save(&path).unwrap();

        let mut controller = SettingsController::load(&path);
        let slug = controller.create_profile("New game").unwrap();
        let (profile, _) = controller.profiles.load(&slug).unwrap();
        assert!(profile.static_content_idle);
    }
}

#[cfg(test)]
mod draft_tests {
    use super::*;

    fn controller() -> (tempfile::TempDir, SettingsController) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overglot").join("config.toml");
        (dir, SettingsController::load(path))
    }

    #[test]
    fn a_draft_saves_and_persists() {
        let (_dir, mut controller) = controller();
        let mut draft = SettingsDraft::new(controller.config());
        draft.edit(|config| config.general.target_language = "en".into());
        assert!(draft.is_dirty());
        assert!(draft.save(&mut controller));
        assert!(!draft.is_dirty());

        let reloaded = SettingsController::load(controller.path());
        assert_eq!(reloaded.config().general.target_language, "en");
    }

    #[test]
    fn an_invalid_draft_reports_an_error_and_keeps_the_file() {
        let (_dir, mut controller) = controller();
        controller.update(|config| config.capture.fps = 6).unwrap();
        let mut draft = SettingsDraft::new(controller.config());
        draft.edit(|config| config.capture.fps = 0);
        assert!(!draft.save(&mut controller));
        assert!(draft.is_dirty());
        assert!(draft.last_error().is_some());
        assert_eq!(controller.config().capture.fps, 6);

        let reloaded = SettingsController::load(controller.path());
        assert_eq!(reloaded.config().capture.fps, 6);
    }

    #[test]
    fn a_draft_exposes_the_invalid_field_and_message() {
        let (_dir, mut controller) = controller();
        let mut draft = SettingsDraft::new(controller.config());
        draft.edit(|config| config.general.target_language.clear());
        assert!(!draft.save(&mut controller));
        assert_eq!(draft.last_error_field(), Some("target_language"));
        assert!(
            draft
                .last_error_message()
                .is_some_and(|message| message.contains("target_language"))
        );
    }

    #[test]
    fn auto_save_waits_for_the_delay() {
        let (_dir, mut controller) = controller();
        let mut draft = SettingsDraft::new(controller.config());
        draft.edit(|config| config.capture.fps = 5);
        let now = Instant::now();
        assert!(!draft.auto_save(&mut controller, now));
        assert!(draft.is_dirty());
        assert!(draft.auto_save(&mut controller, now + AUTO_SAVE_DELAY));
        assert!(!draft.is_dirty());
    }

    #[test]
    fn revert_discards_the_draft() {
        let (_dir, controller) = controller();
        let mut draft = SettingsDraft::new(controller.config());
        draft.edit(|config| config.general.game_notes = "notes".into());
        draft.revert(&controller);
        assert!(!draft.is_dirty());
        assert_eq!(draft.config(), controller.config());
    }

    #[test]
    fn applying_a_saved_region_preserves_other_draft_edits() {
        let (_dir, controller) = controller();
        let mut draft = SettingsDraft::new(controller.config());
        draft.edit(|config| config.general.target_language = "en".into());
        let region = Region::new(0.2, 0.7, 0.6, 0.2).unwrap();

        draft.apply_saved_region(region.clone());

        assert_eq!(draft.config().region, region);
        assert!(draft.config().setup.region_confirmed);
        assert_eq!(draft.config().general.target_language, "en");
        assert!(draft.is_dirty(), "the unrelated edit must remain pending");
    }

    #[test]
    fn applying_a_saved_position_updates_the_draft_without_dirtying_it() {
        use overglot_core::{ManualPosition, OverlayPlacement, OverlayPosition};

        let (_dir, controller) = controller();
        let mut draft = SettingsDraft::new(controller.config());
        let position = OverlayPosition {
            placement: OverlayPlacement::Manual,
            gap_px: 40,
            manual: Some(ManualPosition { x: 320, y: 640 }),
        };
        draft.apply_saved_position(position);
        assert_eq!(draft.config().overlay.position, position);
        assert!(!draft.is_dirty());
    }

    #[test]
    fn applying_a_saved_region_does_not_dirty_a_clean_draft() {
        let (_dir, controller) = controller();
        let mut draft = SettingsDraft::new(controller.config());
        let region = Region::new(0.2, 0.7, 0.6, 0.2).unwrap();

        draft.apply_saved_region(region.clone());

        assert_eq!(draft.config().region, region);
        assert!(draft.config().setup.region_confirmed);
        assert!(!draft.is_dirty());
    }
}

#[cfg(test)]
mod draft_token_tests {
    use overglot_core::SecretString;

    use super::*;

    #[test]
    fn saving_a_draft_preserves_a_token_stored_by_the_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overglot").join("config.toml");
        let mut controller = SettingsController::load(&path);
        controller
            .set_restore_token(Some(SecretString::new("runtime-token")))
            .unwrap();

        // The draft was created before the runtime stored the token.
        let mut draft = SettingsDraft::new(&Config::default());
        draft.edit(|config| config.general.target_language = "en".into());
        assert!(draft.save(&mut controller));

        let reloaded = SettingsController::load(&path);
        assert_eq!(reloaded.config().general.target_language, "en");
        assert_eq!(
            reloaded
                .config()
                .capture
                .restore_token
                .as_ref()
                .map(SecretString::expose),
            Some("runtime-token")
        );
    }
}
