//! Named game profiles: the game-specific part of the configuration.
//!
//! A profile owns the subtitle region, language pair, game information, and
//! advance mode. The global configuration keeps everything else and retains
//! these fields as defaults for newly created profiles.

use std::{
    fs,
    path::{Path, PathBuf},
};

use overglot_core::{
    AdvanceMode, InPlaceGrouping, ManualPosition, OverlayMode, OverlayPlacement, OverlayPosition,
    Region, TextRevealMode,
};
use serde::{Deserialize, Serialize};

use crate::config::{
    Config, ConfigError, GeneralConfig, RawCutout, SetupConfig, is_valid_slug, parse_cutouts,
    save_toml_atomic, warn_cutouts,
};

pub const PROFILE_VERSION: u32 = 1;
pub const DEFAULT_PROFILE_SLUG: &str = "default";

/// The game-specific part of the configuration.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub general: GeneralConfig,
    pub region: Region,
    pub setup: SetupConfig,
    pub advance_mode: AdvanceMode,
    pub text_reveal: TextRevealMode,
    /// Whether the pipeline may enter the static-content idle lock for this
    /// game. On when a profile file does not set it; an explicit `false`
    /// stays off.
    pub static_content_idle: bool,
    /// Regular expressions whose matching fragments are removed from
    /// recognized text before translation.
    pub filter_patterns: Vec<String>,
    /// Positioning override. `None` means the profile has no `[overlay]`
    /// block and follows the global placement/gap defaults.
    pub position: Option<OverlayPosition>,
    /// Panel or in-place rendering for this profile.
    pub overlay_mode: OverlayMode,
    /// In-place line grouping override. `None` follows the global setting.
    pub in_place_grouping: Option<InPlaceGrouping>,
    /// Grayscale contrast normalization before OCR for this game.
    pub ocr_enhance_contrast: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: "Default".to_owned(),
            general: GeneralConfig::default(),
            region: Region::default(),
            setup: SetupConfig::default(),
            advance_mode: AdvanceMode::Auto,
            text_reveal: TextRevealMode::Typewriter,
            static_content_idle: true,
            filter_patterns: Vec::new(),
            position: None,
            overlay_mode: OverlayMode::Panel,
            in_place_grouping: None,
            ocr_enhance_contrast: false,
        }
    }
}

impl Profile {
    /// Builds a profile from the global defaults. The setup confirmations are
    /// copied only when migrating the default profile; new profiles start
    /// unconfirmed.
    pub fn from_config(config: &Config, name: impl Into<String>, copy_setup: bool) -> Self {
        let global = config.overlay.position;
        let placement = if global.placement == OverlayPlacement::Manual {
            OverlayPlacement::Below
        } else {
            global.placement
        };
        Self {
            name: name.into(),
            general: config.general.clone(),
            region: config.region.clone(),
            setup: if copy_setup {
                config.setup.clone()
            } else {
                SetupConfig::default()
            },
            advance_mode: config.dialogue.advance_mode,
            text_reveal: config.dialogue.text_reveal,
            static_content_idle: config.dialogue.static_content_idle,
            filter_patterns: config.pipeline.filter_patterns.clone(),
            position: Some(OverlayPosition {
                placement,
                gap_px: global.gap_px,
                manual: None,
            }),
            overlay_mode: config.overlay.mode,
            in_place_grouping: Some(config.overlay.in_place_grouping),
            ocr_enhance_contrast: config.ocr.enhance_contrast,
        }
    }

    pub fn apply_to(&self, config: &mut Config) {
        config.general = self.general.clone();
        config.region = self.region.clone();
        config.setup = self.setup.clone();
        config.dialogue.advance_mode = self.advance_mode;
        config.dialogue.text_reveal = self.text_reveal;
        config.dialogue.static_content_idle = self.static_content_idle;
        config.pipeline.filter_patterns = self.filter_patterns.clone();
        if let Some(position) = self.position {
            config.overlay.position = position;
        }
        config.overlay.mode = self.overlay_mode;
        if let Some(grouping) = self.in_place_grouping {
            config.overlay.in_place_grouping = grouping;
        }
        config.ocr.enhance_contrast = self.ocr_enhance_contrast;
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        let trimmed = self.name.trim();
        if trimmed.is_empty() {
            return Err(invalid("profile.name", "must not be empty"));
        }
        if trimmed.chars().count() > 64 {
            return Err(invalid("profile.name", "must be at most 64 characters"));
        }
        if trimmed.chars().any(char::is_control) {
            return Err(invalid(
                "profile.name",
                "must not contain control characters",
            ));
        }
        if trimmed.contains('/') || trimmed.contains('\\') {
            return Err(invalid("profile.name", "must not contain path separators"));
        }
        if self.general.target_language.trim().is_empty() {
            return Err(invalid("profile.target_language", "must not be empty"));
        }
        crate::filters::validate(&self.filter_patterns, "profile.pipeline.filter_patterns")?;
        if let Some(position) = self.position {
            position
                .validate()
                .map_err(|error| invalid("profile.overlay", error.to_string()))?;
        }
        Ok(())
    }

    pub fn parse_str(input: &str) -> Result<(Self, Vec<String>), ConfigError> {
        let raw: RawProfile =
            toml::from_str(input).map_err(|error| ConfigError::Parse(error.to_string()))?;
        if raw.version != PROFILE_VERSION {
            return Err(invalid(
                "profile.version",
                format!(
                    "unsupported profile version {}; supported: {PROFILE_VERSION}",
                    raw.version
                ),
            ));
        }
        let mut warnings = Vec::new();
        let default = Self::default();

        let source_language = raw.general.source_language.parse().unwrap_or_else(|_| {
            warn(
                &mut warnings,
                "profile.general.source_language",
                &raw.general.source_language,
            );
            default.general.source_language
        });
        let target_language = non_empty(&raw.general.target_language).unwrap_or_else(|| {
            warn(
                &mut warnings,
                "profile.general.target_language",
                &raw.general.target_language,
            );
            default.general.target_language.clone()
        });
        let translation_style = raw.general.translation_style.parse().unwrap_or_else(|_| {
            warn(
                &mut warnings,
                "profile.general.translation_style",
                &raw.general.translation_style,
            );
            default.general.translation_style
        });
        let region = match Region::new(raw.region.x, raw.region.y, raw.region.w, raw.region.h) {
            Ok(region) => match parse_cutouts(&raw.region.cutouts) {
                Ok(cutouts) => region
                    .clone()
                    .with_cutouts(cutouts)
                    .unwrap_or_else(|error| {
                        warn_cutouts(&mut warnings, "profile.region", error);
                        region
                    }),
                Err(error) => {
                    warn_cutouts(&mut warnings, "profile.region", error);
                    region
                }
            },
            Err(error) => {
                warnings.push(format!(
                    "profile.region: invalid value x={} y={} w={} h={}: {error}; using default",
                    raw.region.x, raw.region.y, raw.region.w, raw.region.h
                ));
                default.region.clone()
            }
        };
        let advance_mode = match raw.dialogue.advance_mode.as_str() {
            "auto" => AdvanceMode::Auto,
            "manual" => AdvanceMode::Manual,
            other => {
                warn(&mut warnings, "profile.dialogue.advance_mode", other);
                default.advance_mode
            }
        };
        let text_reveal = match raw.dialogue.text_reveal.as_str() {
            "typewriter" => TextRevealMode::Typewriter,
            "instant" => TextRevealMode::Instant,
            other => {
                warn(&mut warnings, "profile.dialogue.text_reveal", other);
                default.text_reveal
            }
        };
        let (position, overlay_mode, in_place_grouping) = match raw.overlay {
            Some(overlay) => {
                let overlay_mode = match overlay.mode.as_str() {
                    "panel" => OverlayMode::Panel,
                    "in_place" => OverlayMode::InPlace,
                    other => {
                        warn(&mut warnings, "profile.overlay.mode", other);
                        OverlayMode::Panel
                    }
                };
                let in_place_grouping =
                    overlay
                        .in_place_grouping
                        .map(|grouping| match grouping.as_str() {
                            "nearby" => InPlaceGrouping::Nearby,
                            "background" => InPlaceGrouping::Background,
                            other => {
                                warn(&mut warnings, "profile.overlay.in_place_grouping", other);
                                InPlaceGrouping::Background
                            }
                        });
                let position = overlay.placement.map(|placement| {
                    let placement = match placement.as_str() {
                        "below" => OverlayPlacement::Below,
                        "above" => OverlayPlacement::Above,
                        "overlay" => OverlayPlacement::Overlay,
                        "manual" => OverlayPlacement::Manual,
                        other => {
                            warn(&mut warnings, "profile.overlay.placement", other);
                            OverlayPlacement::Below
                        }
                    };
                    let gap_px = overlay.gap_px.unwrap_or(24);
                    let gap_px = if (0..=1000).contains(&gap_px) {
                        gap_px
                    } else {
                        warn(&mut warnings, "profile.overlay.gap_px", gap_px);
                        24
                    };
                    let manual = match (overlay.manual_x, overlay.manual_y) {
                        (Some(x), Some(y))
                            if (0..=100_000).contains(&x) && (0..=100_000).contains(&y) =>
                        {
                            Some(ManualPosition { x, y })
                        }
                        (Some(x), Some(y)) => {
                            warn(
                                &mut warnings,
                                "profile.overlay.manual_position",
                                format!("{x},{y}"),
                            );
                            None
                        }
                        (Some(value), None) => {
                            warn(&mut warnings, "profile.overlay.manual_x", value);
                            None
                        }
                        (None, Some(value)) => {
                            warn(&mut warnings, "profile.overlay.manual_y", value);
                            None
                        }
                        (None, None) => None,
                    };
                    let placement = if placement == OverlayPlacement::Manual && manual.is_none() {
                        warnings.push(
                            "profile.overlay.placement: `manual` needs manual_x and manual_y; using `below`"
                                .into(),
                        );
                        OverlayPlacement::Below
                    } else {
                        placement
                    };
                    OverlayPosition {
                        placement,
                        gap_px,
                        manual,
                    }
                });
                (position, overlay_mode, in_place_grouping)
            }
            None => (None, OverlayMode::Panel, None),
        };
        let filter_patterns = raw.pipeline.map_or_else(Vec::new, |pipeline| {
            crate::filters::sanitize(
                pipeline.filter_patterns,
                "profile.pipeline.filter_patterns",
                &mut warnings,
            )
        });
        let ocr_enhance_contrast = raw.ocr.is_some_and(|ocr| ocr.enhance_contrast);

        Ok((
            Self {
                name: raw.name.trim().to_owned(),
                general: GeneralConfig {
                    source_language,
                    target_language,
                    game_notes: raw.general.game_notes.trim().to_owned(),
                    translation_style,
                },
                region,
                setup: SetupConfig {
                    region_confirmed: raw.setup.region_confirmed,
                    languages_confirmed: raw.setup.languages_confirmed,
                },
                advance_mode,
                text_reveal,
                static_content_idle: raw.dialogue.static_content_idle.unwrap_or(true),
                filter_patterns,
                position,
                overlay_mode,
                in_place_grouping,
                ocr_enhance_contrast,
            },
            warnings,
        ))
    }

    pub fn to_toml_string(&self) -> Result<String, ConfigError> {
        self.validate()?;
        let doc = ProfileDoc {
            version: PROFILE_VERSION,
            name: &self.name,
            general: &self.general,
            region: self.region.clone(),
            dialogue: ProfileDialogue {
                advance_mode: self.advance_mode,
                text_reveal: self.text_reveal,
                static_content_idle: self.static_content_idle,
            },
            pipeline: (!self.filter_patterns.is_empty()).then(|| ProfilePipelineDoc {
                filter_patterns: &self.filter_patterns,
            }),
            overlay: ProfileOverlayDoc::new(
                self.position,
                self.overlay_mode,
                self.in_place_grouping,
            ),
            ocr: self.ocr_enhance_contrast.then_some(ProfileOcrDoc {
                enhance_contrast: true,
            }),
            setup: self.setup.clone(),
        };
        toml::to_string_pretty(&doc).map_err(|error| ConfigError::Serialize(error.to_string()))
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), ConfigError> {
        let text = self.to_toml_string()?;
        save_toml_atomic(path.as_ref(), &text)
    }
}

/// A profile as listed in the settings UI. Corrupt files stay in the list with
/// `valid = false` so the user can see why they are unavailable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileSummary {
    pub slug: String,
    pub name: String,
    pub active: bool,
    pub setup_complete: bool,
    pub valid: bool,
    pub error: Option<String>,
}

/// Owns the `profiles/` directory. File stems are stable slugs; the display
/// name is stored inside the file and can change without moving the file.
#[derive(Clone, Debug)]
pub struct ProfileStore {
    dir: PathBuf,
}

impl ProfileStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn path_for(&self, slug: &str) -> PathBuf {
        self.dir.join(format!("{slug}.toml"))
    }

    fn exists(&self, slug: &str) -> bool {
        slug == DEFAULT_PROFILE_SLUG || self.path_for(slug).is_file()
    }

    /// Loads a profile by slug. A missing `default` profile is synthesized so
    /// a fresh installation can run before the first save.
    pub fn load(&self, slug: &str) -> Result<(Profile, Vec<String>), ConfigError> {
        if !is_valid_slug(slug) {
            return Err(invalid("profile.slug", format!("invalid slug `{slug}`")));
        }
        let path = self.path_for(slug);
        if slug == DEFAULT_PROFILE_SLUG && !path.is_file() {
            return Ok((Profile::default(), Vec::new()));
        }
        let text = fs::read_to_string(&path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                invalid("profile.name", format!("profile `{slug}` not found"))
            } else {
                ConfigError::Io(error)
            }
        })?;
        let (mut profile, warnings) = Profile::parse_str(&text)?;
        if profile.name.is_empty() {
            profile.name = slug.to_owned();
        }
        Ok((profile, warnings))
    }

    pub fn save(&self, slug: &str, profile: &Profile) -> Result<(), ConfigError> {
        if !is_valid_slug(slug) {
            return Err(invalid("profile.slug", format!("invalid slug `{slug}`")));
        }
        profile.save(self.path_for(slug))
    }

    pub fn list(&self) -> Vec<ProfileSummary> {
        let mut summaries = Vec::new();
        if let Ok(entries) = fs::read_dir(&self.dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("toml") {
                    continue;
                }
                let Some(slug) = path.file_stem().and_then(|stem| stem.to_str()) else {
                    continue;
                };
                if !is_valid_slug(slug) {
                    continue;
                }
                match fs::read_to_string(&path)
                    .map_err(ConfigError::Io)
                    .and_then(|text| Profile::parse_str(&text))
                {
                    Ok((mut profile, _warnings)) => {
                        if profile.name.is_empty() {
                            profile.name = slug.to_owned();
                        }
                        let validation = profile.validate();
                        let setup_complete =
                            profile.setup.region_confirmed && profile.setup.languages_confirmed;
                        summaries.push(ProfileSummary {
                            slug: slug.to_owned(),
                            name: profile.name,
                            active: false,
                            setup_complete,
                            valid: validation.is_ok(),
                            error: validation.err().map(|error| error.to_string()),
                        });
                    }
                    Err(error) => summaries.push(ProfileSummary {
                        slug: slug.to_owned(),
                        name: slug.to_owned(),
                        active: false,
                        setup_complete: false,
                        valid: false,
                        error: Some(error.to_string()),
                    }),
                }
            }
        }
        if !summaries
            .iter()
            .any(|summary| summary.slug == DEFAULT_PROFILE_SLUG)
        {
            summaries.push(ProfileSummary {
                slug: DEFAULT_PROFILE_SLUG.to_owned(),
                name: "Default".to_owned(),
                active: false,
                setup_complete: false,
                valid: true,
                error: None,
            });
        }
        summaries.sort_by(|left, right| {
            (left.slug != DEFAULT_PROFILE_SLUG, left.name.to_lowercase()).cmp(&(
                right.slug != DEFAULT_PROFILE_SLUG,
                right.name.to_lowercase(),
            ))
        });
        summaries
    }

    pub fn resolve(&self, name_or_slug: &str) -> Result<String, ConfigError> {
        let input = name_or_slug.trim();
        if input.is_empty() {
            return Err(invalid("profile.name", "must not be empty"));
        }
        if is_valid_slug(input) && self.exists(input) {
            return Ok(input.to_owned());
        }
        let matches: Vec<String> = self
            .list()
            .into_iter()
            .filter(|summary| summary.valid && summary.name.eq_ignore_ascii_case(input))
            .map(|summary| summary.slug)
            .collect();
        match matches.as_slice() {
            [slug] => Ok(slug.clone()),
            [] => Err(invalid(
                "profile.name",
                format!("profile `{input}` not found"),
            )),
            _ => Err(invalid(
                "profile.name",
                format!("profile name `{input}` is ambiguous"),
            )),
        }
    }

    pub fn create(&self, mut profile: Profile) -> Result<String, ConfigError> {
        profile.name = validate_name(&profile.name)?;
        self.ensure_unique_name(&profile.name, None)?;
        profile.validate()?;
        let slug = self.unique_slug(&profile.name);
        self.save(&slug, &profile)?;
        Ok(slug)
    }

    pub fn duplicate(&self, source: &str, name: &str) -> Result<String, ConfigError> {
        let (source_profile, _) = self.load(&self.resolve(source)?)?;
        let mut profile = source_profile;
        profile.name = name.to_owned();
        self.create(profile)
    }

    pub fn rename(&self, slug: &str, new_name: &str) -> Result<(), ConfigError> {
        let slug = self.resolve(slug)?;
        let (mut profile, _) = self.load(&slug)?;
        profile.name = new_name.to_owned();
        self.save_with_name(&slug, &profile)
    }

    /// Saves a profile under an existing slug after validating its display
    /// name and uniqueness. The controller uses this when the default profile
    /// is synthesized from the global document and has no file yet.
    pub fn save_with_name(&self, slug: &str, profile: &Profile) -> Result<(), ConfigError> {
        let name = validate_name(&profile.name)?;
        self.ensure_unique_name(&name, Some(slug))?;
        profile.validate()?;
        self.save(slug, profile)
    }

    pub fn delete(&self, slug: &str) -> Result<(), ConfigError> {
        let slug = self.resolve(slug)?;
        if slug == DEFAULT_PROFILE_SLUG {
            return Err(invalid(
                "profile.name",
                "the default profile cannot be deleted",
            ));
        }
        fs::remove_file(self.path_for(&slug)).map_err(ConfigError::Io)
    }

    pub fn unique_slug(&self, name: &str) -> String {
        let mut base = slugify(name);
        if base == DEFAULT_PROFILE_SLUG {
            base = "profile".to_owned();
        }
        if !self.exists(&base) {
            return base;
        }
        for suffix in 2.. {
            let candidate = format!("{base}-{suffix}");
            if !self.exists(&candidate) {
                return candidate;
            }
        }
        unreachable!("an unbounded suffix always finds a free slug")
    }

    fn ensure_unique_name(&self, name: &str, except: Option<&str>) -> Result<(), ConfigError> {
        let duplicate = self.list().into_iter().any(|summary| {
            Some(summary.slug.as_str()) != except && summary.name.eq_ignore_ascii_case(name)
        });
        if duplicate {
            Err(invalid(
                "profile.name",
                format!("profile `{name}` already exists"),
            ))
        } else {
            Ok(())
        }
    }
}

/// Validates and returns the trimmed display name. `default` is reserved for
/// the built-in profile.
pub fn validate_name(name: &str) -> Result<String, ConfigError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(invalid("profile.name", "must not be empty"));
    }
    if trimmed.chars().count() > 64 {
        return Err(invalid("profile.name", "must be at most 64 characters"));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(invalid(
            "profile.name",
            "must not contain control characters",
        ));
    }
    if trimmed.contains('/') || trimmed.contains('\\') {
        return Err(invalid(
            "profile.name",
            "must not contain slashes or backslashes",
        ));
    }
    if trimmed.eq_ignore_ascii_case(DEFAULT_PROFILE_SLUG) {
        return Err(invalid(
            "profile.name",
            "`default` is reserved for the built-in profile",
        ));
    }
    Ok(trimmed.to_owned())
}

/// Generates a stable, filesystem-safe slug. Non-ASCII characters collapse to
/// `-`; if nothing remains the slug is `profile`.
pub fn slugify(name: &str) -> String {
    let mut slug = String::new();
    let mut separator = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            if separator && !slug.is_empty() {
                slug.push('-');
            }
            separator = false;
            slug.push(ch.to_ascii_lowercase());
        } else {
            separator = true;
        }
        if slug.len() >= 64 {
            break;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        "profile".to_owned()
    } else {
        slug
    }
}

fn invalid(field: &'static str, message: impl std::fmt::Display) -> ConfigError {
    ConfigError::InvalidValue {
        field,
        message: message.to_string(),
    }
}

fn warn(warnings: &mut Vec<String>, field: &str, value: impl std::fmt::Display) {
    warnings.push(format!("{field}: invalid value `{value}`; using default"));
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

#[derive(Serialize)]
struct ProfileDoc<'a> {
    version: u32,
    name: &'a str,
    general: &'a GeneralConfig,
    region: Region,
    dialogue: ProfileDialogue,
    #[serde(skip_serializing_if = "Option::is_none")]
    pipeline: Option<ProfilePipelineDoc<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    overlay: Option<ProfileOverlayDoc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ocr: Option<ProfileOcrDoc>,
    setup: SetupConfig,
}

#[derive(Serialize)]
struct ProfileOcrDoc {
    enhance_contrast: bool,
}

#[derive(Serialize)]
struct ProfilePipelineDoc<'a> {
    filter_patterns: &'a [String],
}

#[derive(Serialize)]
struct ProfileOverlayDoc {
    #[serde(skip_serializing_if = "Option::is_none")]
    placement: Option<OverlayPlacement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    gap_px: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    manual_x: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    manual_y: Option<i32>,
    mode: OverlayMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    in_place_grouping: Option<InPlaceGrouping>,
}

impl ProfileOverlayDoc {
    fn new(
        position: Option<OverlayPosition>,
        mode: OverlayMode,
        in_place_grouping: Option<InPlaceGrouping>,
    ) -> Option<Self> {
        if position.is_none() && mode == OverlayMode::Panel && in_place_grouping.is_none() {
            return None;
        }
        Some(Self {
            placement: position.map(|position| position.placement),
            gap_px: position.map(|position| position.gap_px),
            manual_x: position.and_then(|position| position.manual.map(|manual| manual.x)),
            manual_y: position.and_then(|position| position.manual.map(|manual| manual.y)),
            mode,
            in_place_grouping,
        })
    }
}

#[derive(Serialize)]
struct ProfileDialogue {
    advance_mode: AdvanceMode,
    text_reveal: TextRevealMode,
    static_content_idle: bool,
}

#[derive(Deserialize)]
#[serde(default)]
struct RawProfile {
    version: u32,
    name: String,
    general: RawProfileGeneral,
    region: RawProfileRegion,
    dialogue: RawProfileDialogue,
    pipeline: Option<RawProfilePipeline>,
    overlay: Option<RawProfileOverlay>,
    ocr: Option<RawProfileOcr>,
    setup: RawProfileSetup,
}

impl Default for RawProfile {
    fn default() -> Self {
        Self {
            version: PROFILE_VERSION,
            name: String::new(),
            general: RawProfileGeneral::default(),
            region: RawProfileRegion::default(),
            dialogue: RawProfileDialogue::default(),
            pipeline: None,
            overlay: None,
            ocr: None,
            setup: RawProfileSetup::default(),
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawProfileOcr {
    enhance_contrast: bool,
}

#[derive(Deserialize)]
#[serde(default)]
struct RawProfilePipeline {
    filter_patterns: Vec<String>,
}

impl Default for RawProfilePipeline {
    fn default() -> Self {
        Self {
            filter_patterns: Vec::new(),
        }
    }
}

#[derive(Deserialize)]
#[serde(default)]
struct RawProfileOverlay {
    mode: String,
    placement: Option<String>,
    gap_px: Option<i32>,
    manual_x: Option<i32>,
    manual_y: Option<i32>,
    in_place_grouping: Option<String>,
}

impl Default for RawProfileOverlay {
    fn default() -> Self {
        Self {
            mode: OverlayMode::Panel.as_str().to_owned(),
            placement: None,
            gap_px: None,
            manual_x: None,
            manual_y: None,
            in_place_grouping: None,
        }
    }
}

#[derive(Deserialize)]
#[serde(default)]
struct RawProfileGeneral {
    source_language: String,
    target_language: String,
    game_notes: String,
    translation_style: String,
}

impl Default for RawProfileGeneral {
    fn default() -> Self {
        Self {
            source_language: "auto".to_owned(),
            target_language: "ru".to_owned(),
            game_notes: String::new(),
            translation_style: "neutral".to_owned(),
        }
    }
}

#[derive(Deserialize)]
#[serde(default)]
struct RawProfileRegion {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    cutouts: Vec<RawCutout>,
}

impl Default for RawProfileRegion {
    fn default() -> Self {
        Self {
            x: 0.15,
            y: 0.78,
            w: 0.70,
            h: 0.16,
            cutouts: Vec::new(),
        }
    }
}

#[derive(Deserialize)]
#[serde(default)]
struct RawProfileDialogue {
    advance_mode: String,
    text_reveal: String,
    /// `None` means the key was absent. Unset profiles default to on; an
    /// explicit `false` stays off.
    static_content_idle: Option<bool>,
}

impl Default for RawProfileDialogue {
    fn default() -> Self {
        Self {
            advance_mode: "auto".to_owned(),
            text_reveal: "typewriter".to_owned(),
            static_content_idle: None,
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawProfileSetup {
    region_confirmed: bool,
    languages_confirmed: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use overglot_core::{
        ManualPosition, OverlayMode, OverlayPlacement, OverlayPosition, SourceLanguage,
        TextRevealMode,
    };

    #[test]
    fn slugify_is_stable_and_safe() {
        assert_eq!(slugify("Elden Ring"), "elden-ring");
        assert_eq!(slugify("  Trails!! "), "trails");
        assert_eq!(slugify("Игра"), "profile");
        assert_eq!(slugify("--"), "profile");
        assert_eq!(slugify("A".repeat(80).as_str()).len(), 64);
    }

    #[test]
    fn profile_roundtrips_through_toml() {
        let mut profile = Profile {
            name: "Elden Ring".into(),
            ..Profile::default()
        };
        profile.general.source_language = SourceLanguage::Ja;
        profile.general.target_language = "en".into();
        profile.advance_mode = AdvanceMode::Manual;
        profile.text_reveal = TextRevealMode::Instant;
        profile.static_content_idle = true;
        profile.filter_patterns = vec![r"(?i)\b[A-Z]{2}\s?\d{4}\b".into()];
        profile.position = Some(OverlayPosition {
            placement: OverlayPlacement::Manual,
            gap_px: 24,
            manual: Some(ManualPosition { x: 320, y: 640 }),
        });
        profile.overlay_mode = OverlayMode::InPlace;
        profile.in_place_grouping = Some(InPlaceGrouping::Nearby);
        profile.ocr_enhance_contrast = true;
        profile.setup.region_confirmed = true;
        let text = profile.to_toml_string().unwrap();
        assert!(text.contains("translation_style = \"neutral\""), "{text}");
        assert!(text.contains("text_reveal = \"instant\""), "{text}");
        assert!(text.contains("static_content_idle = true"), "{text}");
        assert!(text.contains("[pipeline]"), "{text}");
        assert!(text.contains("filter_patterns"), "{text}");
        assert!(text.contains("[overlay]"), "{text}");
        assert!(text.contains("mode = \"in_place\""), "{text}");
        assert!(text.contains("in_place_grouping = \"nearby\""), "{text}");
        assert!(text.contains("[ocr]"), "{text}");
        assert!(text.contains("enhance_contrast = true"), "{text}");
        assert!(text.contains("manual_x = 320"), "{text}");
        let (parsed, warnings) = Profile::parse_str(&text).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(parsed, profile);
    }

    #[test]
    fn missing_ocr_contrast_defaults_to_off() {
        let (profile, warnings) = Profile::parse_str(
            r#"
version = 1
name = "Legacy"
"#,
        )
        .unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(!profile.ocr_enhance_contrast);

        let (profile, warnings) = Profile::parse_str(
            r#"
version = 1
name = "Contrast"
[ocr]
enhance_contrast = true
"#,
        )
        .unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(profile.ocr_enhance_contrast);
    }

    #[test]
    fn ocr_contrast_overrides_the_global_value() {
        let (profile, _) = Profile::parse_str(
            r#"
version = 1
name = "Contrast"
[ocr]
enhance_contrast = true
"#,
        )
        .unwrap();
        let mut config = crate::config::Config::default();
        assert!(!config.ocr.enhance_contrast);
        profile.apply_to(&mut config);
        assert!(config.ocr.enhance_contrast);
    }

    #[test]
    fn missing_filter_patterns_default_to_empty() {
        let text = r#"
version = 1
name = "Legacy"
"#;
        let (profile, warnings) = Profile::parse_str(text).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(profile.filter_patterns.is_empty());

        let (profile, warnings) = Profile::parse_str(
            r#"
version = 1
name = "Elden Ring"
[pipeline]
filter_patterns = ["  (?i)LC\\s?\\d{4}  ", "", "(unclosed", "\\bHUD\\b"]
"#,
        )
        .unwrap();
        assert_eq!(profile.filter_patterns, vec![r"(?i)LC\s?\d{4}", r"\bHUD\b"]);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("is invalid"), "{warnings:?}");
    }

    #[test]
    fn missing_text_reveal_defaults_to_typewriter() {
        let text = r#"
version = 1
name = "Legacy"
[general]
source_language = "ja"
target_language = "ru"
[region]
x = 0.1
y = 0.2
w = 0.5
h = 0.1
[dialogue]
advance_mode = "manual"
[setup]
region_confirmed = true
languages_confirmed = true
"#;
        let (profile, warnings) = Profile::parse_str(text).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(profile.advance_mode, AdvanceMode::Manual);
        assert_eq!(profile.text_reveal, TextRevealMode::Typewriter);
        assert!(profile.static_content_idle);
        assert_eq!(profile.position, None);
    }

    #[test]
    fn explicit_static_content_idle_false_stays_off() {
        let text = r#"
version = 1
name = "Legacy"
[dialogue]
static_content_idle = false
"#;
        let (profile, warnings) = Profile::parse_str(text).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(!profile.static_content_idle);
    }

    #[test]
    fn manual_position_without_coordinates_falls_back_to_below() {
        let text = r#"
version = 1
name = "Legacy"
[overlay]
placement = "manual"
"#;
        let (profile, warnings) = Profile::parse_str(text).unwrap();
        assert_eq!(
            profile.position.map(|position| position.placement),
            Some(OverlayPlacement::Below)
        );
        assert!(
            warnings.iter().any(|warning| warning.contains("manual")),
            "{warnings:?}"
        );
    }

    #[test]
    fn invalid_profile_manual_coordinates_are_dropped() {
        let text = r#"
version = 1
name = "Legacy"
[overlay]
placement = "manual"
manual_x = -1
manual_y = 20
"#;
        let (profile, warnings) = Profile::parse_str(text).unwrap();
        let position = profile.position.expect("position block");
        assert_eq!(position.placement, OverlayPlacement::Below);
        assert_eq!(position.manual, None);
        assert!(
            warnings.iter().any(|warning| warning.contains("manual")),
            "{warnings:?}"
        );
    }

    #[test]
    fn missing_overlay_mode_defaults_to_panel_without_position() {
        let (profile, warnings) = Profile::parse_str(
            r#"
version = 1
name = "Legacy"
"#,
        )
        .unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(profile.overlay_mode, OverlayMode::Panel);
        assert_eq!(profile.position, None);
    }

    #[test]
    fn mode_only_overlay_roundtrips_without_a_position_override() {
        let profile = Profile {
            name: "Menu".into(),
            overlay_mode: OverlayMode::InPlace,
            ..Profile::default()
        };
        let text = profile.to_toml_string().unwrap();
        assert!(text.contains("[overlay]"), "{text}");
        assert!(text.contains("mode = \"in_place\""), "{text}");
        assert!(!text.contains("placement ="), "{text}");
        let (parsed, warnings) = Profile::parse_str(&text).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(parsed.overlay_mode, OverlayMode::InPlace);
        assert_eq!(parsed.position, None);
    }

    #[test]
    fn grouping_only_overlay_roundtrips_without_a_position_override() {
        let mut profile = Profile::default();
        profile.in_place_grouping = Some(InPlaceGrouping::Background);
        let text = profile.to_toml_string().unwrap();
        assert!(text.contains("[overlay]"), "{text}");
        assert!(
            text.contains("in_place_grouping = \"background\""),
            "{text}"
        );
        assert!(text.contains("mode = \"panel\""), "{text}");
        assert!(!text.contains("placement ="), "{text}");
        let (parsed, warnings) = Profile::parse_str(&text).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(parsed.in_place_grouping, Some(InPlaceGrouping::Background));
    }

    #[test]
    fn missing_in_place_grouping_is_none_and_apply_keeps_the_global_value() {
        let (profile, warnings) = Profile::parse_str(
            r#"
version = 1
name = "Legacy"
"#,
        )
        .unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(profile.in_place_grouping, None);

        let mut config = crate::config::Config::default();
        config.overlay.in_place_grouping = InPlaceGrouping::Nearby;
        profile.apply_to(&mut config);
        assert_eq!(config.overlay.in_place_grouping, InPlaceGrouping::Nearby);
    }

    #[test]
    fn profile_grouping_overrides_the_global_value_only_when_set() {
        let (profile, warnings) = Profile::parse_str(
            r#"
version = 1
name = "Menu"
[overlay]
in_place_grouping = "nearby"
"#,
        )
        .unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(profile.in_place_grouping, Some(InPlaceGrouping::Nearby));

        let mut config = crate::config::Config::default();
        config.overlay.in_place_grouping = InPlaceGrouping::Background;
        profile.apply_to(&mut config);
        assert_eq!(config.overlay.in_place_grouping, InPlaceGrouping::Nearby);
    }

    #[test]
    fn invalid_profile_grouping_warns_and_falls_back_to_background() {
        let (profile, warnings) = Profile::parse_str(
            r#"
version = 1
name = "Broken"
[overlay]
in_place_grouping = "sometimes"
"#,
        )
        .unwrap();
        assert_eq!(profile.in_place_grouping, Some(InPlaceGrouping::Background));
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("profile.overlay.in_place_grouping")),
            "{warnings:?}"
        );
    }

    #[test]
    fn duplicate_and_rename_keep_the_grouping_override() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(dir.path().join("profiles"));
        let mut profile = Profile::default();
        profile.name = "Menu".into();
        profile.in_place_grouping = Some(InPlaceGrouping::Nearby);
        store.create(profile).unwrap();

        let duplicate = store.duplicate("menu", "Menu Copy").unwrap();
        let (copied, warnings) = store.load(&duplicate).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(copied.in_place_grouping, Some(InPlaceGrouping::Nearby));

        store.rename(&duplicate, "Renamed").unwrap();
        let (renamed, warnings) = store.load(&duplicate).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(renamed.name, "Renamed");
        assert_eq!(renamed.in_place_grouping, Some(InPlaceGrouping::Nearby));
    }

    #[test]
    fn invalid_overlay_mode_warns_and_falls_back_to_panel() {
        let (profile, warnings) = Profile::parse_str(
            r#"
version = 1
name = "Broken"
[overlay]
mode = "sometimes"
"#,
        )
        .unwrap();
        assert_eq!(profile.overlay_mode, OverlayMode::Panel);
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("profile.overlay.mode")),
            "{warnings:?}"
        );
    }

    #[test]
    fn store_creates_duplicates_and_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(dir.path().join("profiles"));
        let profile = Profile {
            name: "Elden Ring".into(),
            ..Profile::default()
        };
        let slug = store.create(profile).unwrap();
        assert_eq!(slug, "elden-ring");

        let duplicate = store.duplicate("elden-ring", "Elden Ring 2").unwrap();
        assert_eq!(duplicate, "elden-ring-2");
        assert_eq!(store.list().len(), 3); // default, Elden Ring, Elden Ring 2

        store.delete("elden-ring-2").unwrap();
        assert_eq!(store.list().len(), 2);
        assert!(store.delete(DEFAULT_PROFILE_SLUG).is_err());
    }

    #[test]
    fn corrupt_profile_is_listed_as_invalid() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(dir.path());
        fs::write(store.path_for("broken"), "not toml").unwrap();
        let summaries = store.list();
        let broken = summaries.iter().find(|s| s.slug == "broken").unwrap();
        assert!(!broken.valid);
        assert!(broken.error.is_some());
    }
}
