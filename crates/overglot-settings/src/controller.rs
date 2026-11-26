use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use overglot_core::{Region, SecretString};

use crate::{
    Config, ConfigError,
    credentials::{ResolvedCredential, resolve_credential},
    paths::default_config_path,
};

/// Owns the current config and persists only validated changes. Invalid edits
/// leave the old config and the file untouched and surface an error for the UI.
pub struct SettingsController {
    path: PathBuf,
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
        let loaded = Config::load(&path);
        Self {
            path,
            config: loaded.config,
            warnings: loaded.warnings,
            last_error: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Applies an edit and saves it only when the whole config validates.
    pub fn update(&mut self, edit: impl FnOnce(&mut Config)) -> Result<(), ConfigError> {
        let mut candidate = self.config.clone();
        edit(&mut candidate);
        if let Err(error) = candidate.validate() {
            self.last_error = Some(error.to_string());
            return Err(error);
        }
        if let Err(error) = candidate.save(&self.path) {
            self.last_error = Some(error.to_string());
            return Err(error);
        }
        self.config = candidate;
        self.last_error = None;
        Ok(())
    }

    /// Saves the picker result and marks the region as confirmed.
    pub fn set_region(&mut self, region: Region) -> Result<(), ConfigError> {
        self.update(|config| {
            config.region = region;
            config.setup.region_confirmed = true;
        })
    }

    /// Marks the language pair reviewed. The UI calls this when the user
    /// accepts the section, even if the defaults were left unchanged.
    pub fn confirm_languages(&mut self) -> Result<(), ConfigError> {
        self.update(|config| config.setup.languages_confirmed = true)
    }

    pub fn set_restore_token(&mut self, token: Option<SecretString>) -> Result<(), ConfigError> {
        self.update(|config| config.capture.restore_token = token)
    }

    pub fn clear_restore_token(&mut self) -> Result<(), ConfigError> {
        self.set_restore_token(None)
    }

    pub fn set_api_key(&mut self, key: Option<SecretString>) -> Result<(), ConfigError> {
        self.update(|config| config.translation.deepseek.api_key = key)
    }

    pub fn resolved_credential(&self) -> Option<ResolvedCredential> {
        resolve_credential(self.config.translation.deepseek.api_key.as_ref())
    }

    pub fn reload(&mut self) {
        let loaded = Config::load(&self.path);
        self.config = loaded.config;
        self.warnings = loaded.warnings;
        self.last_error = None;
    }
}

/// How long the settings window waits after the last edit before writing.
pub const AUTO_SAVE_DELAY: Duration = Duration::from_millis(500);

/// A working copy of the config for the settings window. Edits are live in
/// the UI but are written only after they validate and the auto-save delay has
/// elapsed.
pub struct SettingsDraft {
    draft: Config,
    dirty: bool,
    last_edit: Option<Instant>,
    last_error: Option<ConfigError>,
}

impl SettingsDraft {
    pub fn new(config: &Config) -> Self {
        Self {
            draft: config.clone(),
            dirty: false,
            last_edit: None,
            last_error: None,
        }
    }

    pub fn config(&self) -> &Config {
        &self.draft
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
    /// token stored after the window loaded from being overwritten.
    pub fn save(&mut self, controller: &mut SettingsController) -> bool {
        controller.reload();
        self.draft.capture.restore_token = controller.config().capture.restore_token.clone();
        match controller.update(|config| *config = self.draft.clone()) {
            Ok(()) => {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn controller() -> (tempfile::TempDir, SettingsController) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overglot").join("config.toml");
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
        controller.set_region(region).expect("region");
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

        draft.apply_saved_region(region);

        assert_eq!(draft.config().region, region);
        assert!(draft.config().setup.region_confirmed);
        assert_eq!(draft.config().general.target_language, "en");
        assert!(draft.is_dirty(), "the unrelated edit must remain pending");
    }

    #[test]
    fn applying_a_saved_region_does_not_dirty_a_clean_draft() {
        let (_dir, controller) = controller();
        let mut draft = SettingsDraft::new(controller.config());
        let region = Region::new(0.2, 0.7, 0.6, 0.2).unwrap();

        draft.apply_saved_region(region);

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
