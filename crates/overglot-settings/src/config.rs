use std::{
    fmt::Display,
    fs,
    path::{Path, PathBuf},
};

use overglot_core::{
    AdvanceMode, Cutout, CutoutError, EngineKind, GeometryError, InPlaceGrouping, ManualPosition,
    OverlayMode, OverlayPlacement, OverlayPosition, OverlayStyle, PlaceholderMode, Region, Rgba,
    SecretString, SourceLanguage, TextAlign, TextRevealMode, TranslationStyle,
};
use overglot_i18n::UiLanguage;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const CONFIG_VERSION: u32 = 2;
/// Version written by the previous release. It is read and migrated to
/// `CONFIG_VERSION`; saving always writes the current version.
pub const LEGACY_CONFIG_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CaptureBackendKind {
    #[default]
    Auto,
    Portal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OverlayBackendKind {
    #[default]
    Auto,
    LayerShell,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OcrEngineKind {
    #[default]
    #[serde(rename = "ppocr-v6")]
    PpocrV6,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderPreset {
    #[default]
    DeepSeek,
    Generic,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Config {
    pub version: u32,
    /// Stable slug of the active game profile. The global document stores it;
    /// the merged runtime view carries the effective value.
    pub active_profile: String,
    /// Machine-wide interface preferences. Profiles never override this
    /// section.
    pub ui: UiConfig,
    pub general: GeneralConfig,
    pub capture: CaptureConfig,
    pub region: Region,
    pub setup: SetupConfig,
    pub ocr: OcrConfig,
    pub pipeline: PipelineConfig,
    pub dialogue: DialogueConfig,
    pub overlay: OverlayConfig,
    pub translation: TranslationConfig,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct UiConfig {
    pub language: UiLanguage,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            language: UiLanguage::System,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GeneralConfig {
    pub source_language: SourceLanguage,
    pub target_language: String,
    pub game_notes: String,
    pub translation_style: TranslationStyle,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CaptureConfig {
    pub backend: CaptureBackendKind,
    pub fps: u8,
    /// Connector name of the monitor that shows the game. It disambiguates
    /// same-sized outputs and selects the target for the on-screen picker.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restore_token: Option<SecretString>,
}

/// First-run progress. A default region or language pair does not count as
/// confirmed until the user has seen and accepted it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SetupConfig {
    pub region_confirmed: bool,
    pub languages_confirmed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OcrConfig {
    pub engine: OcrEngineKind,
    pub confidence: f32,
    pub min_chars: usize,
    pub threads: usize,
    /// Long-side limit for the detector input. Lower values cut OCR CPU but
    /// can lose small text.
    pub det_limit_side_len: u32,
    /// Grayscale contrast normalization before detection. Profile-owned; the
    /// global value is the default for new profiles.
    pub enhance_contrast: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PipelineConfig {
    pub settle_ms: u64,
    /// Extra wait after a line grows, unless it ends with sentence
    /// punctuation. Zero disables the growth wait.
    pub growth_settle_ms: u64,
    pub similarity: f32,
    pub linger_ms: u64,
    /// Minimum recognized source length before a line may be displayed.
    /// Zero disables the filter.
    pub min_text_chars: usize,
    /// Regular expressions whose matching fragments are removed from
    /// recognized text before translation. The active profile owns the
    /// effective list; the global value is the default for new profiles.
    pub filter_patterns: Vec<String>,
    /// Region-change score below which a sample counts as quiet for the
    /// static-content idle ladder.
    pub idle_enter_threshold: f32,
    /// Region-change score above which a sample is a real change that can
    /// release the idle lock. Must exceed `idle_enter_threshold`.
    pub idle_unlock_threshold: f32,
    /// Normalized text similarity for two OCR passes to count as the same
    /// content when entering the idle lock.
    pub idle_text_similarity: f32,
    /// Consecutive similar OCR passes required to enter the idle lock.
    pub idle_passes: u32,
    /// The idle lock cannot release before this much idle time has passed.
    pub idle_min_ms: u64,
    /// Sampling interval while the idle ladder is stretched to idle.
    pub idle_sample_ms: u64,
    /// Sampling interval while the idle ladder is stretched to deep idle.
    pub idle_deep_sample_ms: u64,
    /// Samples taken at the active interval after a change returns from a
    /// long still period.
    pub idle_burst_samples: u32,
}

/// Pacing policy and bounds for the dialogue panel.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DialogueConfig {
    pub advance_mode: AdvanceMode,
    /// How the active game reveals subtitle text. `Instant` disables the
    /// settle waits; `Typewriter` uses the global pipeline timings.
    pub text_reveal: TextRevealMode,
    /// Whether the active profile may enter the static-content idle lock,
    /// which stops OCR and translation while the subtitle content stays
    /// static and keeps the last overlay state visible.
    pub static_content_idle: bool,
    /// Minimum time a ready translation stays visible in auto mode.
    pub min_visible_ms: u64,
    /// Bound on lines waiting to enter the visible history.
    pub max_pending_lines: usize,
}

impl Default for DialogueConfig {
    fn default() -> Self {
        Self {
            advance_mode: AdvanceMode::Auto,
            text_reveal: TextRevealMode::Typewriter,
            static_content_idle: true,
            min_visible_ms: 1000,
            max_pending_lines: 12,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OverlayConfig {
    pub backend: OverlayBackendKind,
    pub mode: OverlayMode,
    pub in_place_grouping: InPlaceGrouping,
    #[serde(flatten)]
    pub position: OverlayPosition,
    #[serde(flatten)]
    pub style: OverlayStyle,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TranslationConfig {
    /// Maximum number of concurrent provider requests.
    pub max_in_flight: usize,
    /// The ordered fallback chain of enabled engines. The first entry is the
    /// primary engine; kinds are unique.
    pub engines: Vec<EngineKind>,
    pub openai: OpenAiConfig,
    pub gigachat: GigaChatConfig,
    pub ollama: OllamaConfig,
    pub deepl: DeeplConfig,
    pub google: GoogleConfig,
    pub bergamot: BergamotConfig,
}

impl Default for TranslationConfig {
    fn default() -> Self {
        Self {
            max_in_flight: 3,
            engines: vec![EngineKind::OpenAi],
            openai: OpenAiConfig::default(),
            gigachat: GigaChatConfig::default(),
            ollama: OllamaConfig::default(),
            deepl: DeeplConfig::default(),
            google: GoogleConfig::default(),
            bergamot: BergamotConfig::default(),
        }
    }
}

impl TranslationConfig {
    /// The primary engine: the first entry of the fallback chain.
    pub fn primary(&self) -> EngineKind {
        self.engines.first().copied().unwrap_or_default()
    }

    /// The cache identity string for `kind` (design D4). `source`/`target`
    /// matter only for bergamot, whose model packages are installed per pair;
    /// `bergamot_package` is that package's id when one is installed.
    pub fn engine_identity(
        &self,
        kind: EngineKind,
        source: &str,
        target: &str,
        bergamot_package: Option<&str>,
    ) -> String {
        match kind {
            EngineKind::OpenAi => self.openai.provider_id(),
            EngineKind::GigaChat => "gigachat".to_owned(),
            EngineKind::Ollama => {
                format!(
                    "ollama:{}:{}",
                    self.ollama.host.trim_end_matches('/'),
                    self.ollama.model.trim()
                )
            }
            EngineKind::Deepl => "deepl".to_owned(),
            EngineKind::Google => "google".to_owned(),
            EngineKind::Bergamot => {
                let package = bergamot_package.unwrap_or("missing");
                format!("bergamot:{source}-{target}:{package}")
            }
        }
    }

    /// The model component of the cache key for `kind`; empty for engines
    /// without a model. For bergamot this is the installed package id.
    pub fn engine_model(&self, kind: EngineKind, bergamot_package: Option<&str>) -> String {
        match kind {
            EngineKind::OpenAi => self.openai.model.clone(),
            EngineKind::GigaChat => self.gigachat.model.clone(),
            EngineKind::Ollama => self.ollama.model.clone(),
            EngineKind::Bergamot => bergamot_package.unwrap_or("missing").to_owned(),
            EngineKind::Deepl | EngineKind::Google => String::new(),
        }
    }
}

/// Local Ollama server settings. The model must be set before the engine can
/// join the chain.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OllamaConfig {
    pub host: String,
    pub model: String,
    pub stream: bool,
}

impl Default for OllamaConfig {
    fn default() -> Self {
        Self {
            host: "http://127.0.0.1:11434".to_owned(),
            model: String::new(),
            stream: true,
        }
    }
}

/// DeepL API settings. The key decides the free or pro host.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct DeeplConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<SecretString>,
}

/// Reserved block for the credential-free Google Translate engine.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct GoogleConfig {}

/// Reserved block for the offline Bergamot engine; model packages are managed
/// as downloaded packages, not as configuration fields.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct BergamotConfig {}

/// Enables `kind` in the chain: an already-enabled kind stays in place, a new
/// one is appended after the primary. Returns the updated chain.
pub fn chain_enable(engines: &[EngineKind], kind: EngineKind) -> Vec<EngineKind> {
    let mut engines = engines.to_vec();
    if !engines.contains(&kind) {
        engines.push(kind);
    }
    engines
}

/// Disables `kind` by removing it from the chain. The primary cannot be
/// disabled while it is the only engine; the caller decides how to surface
/// that. Returns the updated chain.
pub fn chain_disable(engines: &[EngineKind], kind: EngineKind) -> Vec<EngineKind> {
    if engines.len() == 1 && engines[0] == kind {
        return engines.to_vec();
    }
    engines
        .iter()
        .copied()
        .filter(|entry| *entry != kind)
        .collect()
}

/// Moves `kind` to the front of the chain, enabling it when needed: the
/// selected engine becomes the primary.
pub fn chain_make_primary(engines: &[EngineKind], kind: EngineKind) -> Vec<EngineKind> {
    let mut rest: Vec<EngineKind> = engines
        .iter()
        .copied()
        .filter(|entry| *entry != kind)
        .collect();
    let mut engines = vec![kind];
    engines.append(&mut rest);
    engines
}

/// Moves `kind` one step up or down within the chain. Enabled engines stay
/// contiguous; the primary position only changes when `kind` swaps with the
/// first entry. Returns the updated chain.
pub fn chain_move(engines: &[EngineKind], kind: EngineKind, up: bool) -> Vec<EngineKind> {
    let mut engines = engines.to_vec();
    let Some(position) = engines.iter().position(|entry| *entry == kind) else {
        return engines;
    };
    let target = if up {
        position.checked_sub(1)
    } else if position + 1 < engines.len() {
        Some(position + 1)
    } else {
        None
    };
    if let Some(target) = target {
        engines.swap(position, target);
    }
    engines
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OpenAiConfig {
    pub preset: ProviderPreset,
    pub base_url: String,
    pub model: String,
    pub context_lines: usize,
    pub min_context_chars: usize,
    pub timeout_ms: u64,
    pub stream: bool,
    pub api_key_required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra_body: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<SecretString>,
}

impl Default for OpenAiConfig {
    fn default() -> Self {
        Self {
            preset: ProviderPreset::DeepSeek,
            base_url: "https://api.deepseek.com".to_owned(),
            model: "deepseek-flash".to_owned(),
            context_lines: 3,
            min_context_chars: 20,
            timeout_ms: 5000,
            stream: true,
            api_key_required: true,
            extra_body: None,
            api_key: None,
        }
    }
}

impl OpenAiConfig {
    /// Stable provider identity used by the translation cache. The built-in
    /// DeepSeek preset keeps its historical id so existing cache entries
    /// survive the configuration rename.
    pub fn provider_id(&self) -> String {
        let base_url = self.base_url.trim_end_matches('/');
        if self.preset == ProviderPreset::DeepSeek && base_url == "https://api.deepseek.com" {
            "deepseek".to_owned()
        } else {
            format!("openai:{base_url}")
        }
    }
}

/// GigaChat's endpoint is fixed; only the model and the authorization key are
/// user choices.
pub const GIGACHAT_BASE_URL: &str = "https://api.giga.chat/v1";
pub const GIGACHAT_DEFAULT_MODEL: &str = "GigaChat-2-Max";
pub const GIGACHAT_MODELS: [&str; 6] = [
    "GigaChat-2",
    "GigaChat-2-Max",
    "GigaChat-2-Pro",
    "GigaChat-3-Lightning",
    "GigaChat-3-Pro",
    "GigaChat-3-Ultra",
];

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GigaChatConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth_key: Option<SecretString>,
    pub model: String,
}

impl Default for GigaChatConfig {
    fn default() -> Self {
        Self {
            auth_key: None,
            model: GIGACHAT_DEFAULT_MODEL.to_owned(),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            active_profile: "default".to_owned(),
            ui: UiConfig::default(),
            general: GeneralConfig::default(),
            capture: CaptureConfig::default(),
            region: Region::default(),
            setup: SetupConfig::default(),
            ocr: OcrConfig::default(),
            pipeline: PipelineConfig::default(),
            dialogue: DialogueConfig::default(),
            overlay: OverlayConfig::default(),
            translation: TranslationConfig::default(),
        }
    }
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            source_language: SourceLanguage::Auto,
            target_language: "ru".to_owned(),
            game_notes: String::new(),
            translation_style: TranslationStyle::Neutral,
        }
    }
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            backend: CaptureBackendKind::Auto,
            fps: 4,
            output: None,
            restore_token: None,
        }
    }
}

impl Default for OcrConfig {
    fn default() -> Self {
        Self {
            engine: OcrEngineKind::PpocrV6,
            confidence: 0.5,
            min_chars: 2,
            threads: 2,
            det_limit_side_len: 960,
            enhance_contrast: false,
        }
    }
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            settle_ms: 500,
            growth_settle_ms: 1000,
            similarity: 0.85,
            linger_ms: 2500,
            min_text_chars: 15,
            filter_patterns: Vec::new(),
            idle_enter_threshold: 0.01,
            idle_unlock_threshold: 0.02,
            idle_text_similarity: 0.95,
            idle_passes: 3,
            idle_min_ms: 250,
            idle_sample_ms: 1500,
            idle_deep_sample_ms: 6000,
            idle_burst_samples: 8,
        }
    }
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            backend: OverlayBackendKind::Auto,
            mode: OverlayMode::Panel,
            in_place_grouping: InPlaceGrouping::Background,
            position: OverlayPosition::default(),
            style: OverlayStyle::default(),
        }
    }
}

impl Config {
    /// Whether the primary engine can start: it needs no credential or its
    /// credential resolves. Fallback engines are checked per request instead.
    pub fn primary_engine_ready(&self) -> bool {
        match self.translation.primary() {
            EngineKind::OpenAi => {
                !self.translation.openai.api_key_required
                    || overglot_core::resolve_key(self.translation.openai.api_key.as_ref())
                        .is_some()
            }
            EngineKind::GigaChat => {
                crate::credentials::resolve_gigachat_credential(
                    self.translation.gigachat.auth_key.as_ref(),
                )
                .is_some()
                    && !self.translation.gigachat.model.trim().is_empty()
            }
            EngineKind::Deepl => self
                .translation
                .deepl
                .api_key
                .as_ref()
                .is_some_and(|key| !key.expose().trim().is_empty()),
            EngineKind::Ollama => !self.translation.ollama.model.trim().is_empty(),
            EngineKind::Google | EngineKind::Bergamot => true,
        }
    }

    /// Parses a TOML document. Malformed type-level TOML is an error; values
    /// outside their supported range are replaced by defaults and reported in
    /// the returned warnings.
    pub fn parse_str(input: &str) -> Result<(Self, Vec<String>), ConfigError> {
        let raw: RawConfig =
            toml::from_str(input).map_err(|error| ConfigError::Parse(error.to_string()))?;
        if raw.version != LEGACY_CONFIG_VERSION && raw.version != CONFIG_VERSION {
            return Ok((
                Self::default(),
                vec![format!(
                    "version: unsupported version {}; using defaults (supported: {LEGACY_CONFIG_VERSION}..={CONFIG_VERSION})",
                    raw.version
                )],
            ));
        }
        Ok(Self::from_raw(raw))
    }

    fn from_raw(raw: RawConfig) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();
        let default = Self::default();

        let source_language = raw.general.source_language.parse().unwrap_or_else(|_| {
            warn(
                &mut warnings,
                "source_language",
                &raw.general.source_language,
            );
            default.general.source_language
        });
        let target_language = non_empty(&raw.general.target_language).unwrap_or_else(|| {
            warn(
                &mut warnings,
                "target_language",
                &raw.general.target_language,
            );
            default.general.target_language.clone()
        });
        let translation_style = raw.general.translation_style.parse().unwrap_or_else(|_| {
            warn(
                &mut warnings,
                "translation_style",
                &raw.general.translation_style,
            );
            default.general.translation_style
        });
        let ui_language = raw.ui.language.parse().unwrap_or_else(|_| {
            warn(&mut warnings, "ui.language", &raw.ui.language);
            default.ui.language
        });

        let backend = match raw.capture.backend.as_str() {
            "auto" => CaptureBackendKind::Auto,
            "portal" => CaptureBackendKind::Portal,
            _ => {
                warn(&mut warnings, "capture.backend", &raw.capture.backend);
                default.capture.backend
            }
        };
        let fps = if (1..=10).contains(&raw.capture.fps) {
            raw.capture.fps
        } else {
            warn(&mut warnings, "capture.fps", raw.capture.fps);
            default.capture.fps
        };
        let output = raw.capture.output.and_then(|name| non_empty(&name));
        let restore_token = raw
            .capture
            .restore_token
            .and_then(|token| non_empty(&token))
            .map(SecretString::new);

        let region = match Region::new(raw.region.x, raw.region.y, raw.region.w, raw.region.h) {
            Ok(region) => match parse_cutouts(&raw.region.cutouts) {
                Ok(cutouts) => region
                    .clone()
                    .with_cutouts(cutouts)
                    .unwrap_or_else(|error| {
                        warn_cutouts(&mut warnings, "region", error);
                        region
                    }),
                Err(error) => {
                    warn_cutouts(&mut warnings, "region", error);
                    region
                }
            },
            Err(error) => {
                warn_region(&mut warnings, &raw.region, error);
                default.region.clone()
            }
        };

        let engine = match raw.ocr.engine.as_str() {
            "ppocr-v6" => OcrEngineKind::PpocrV6,
            _ => {
                warn(&mut warnings, "ocr.engine", &raw.ocr.engine);
                default.ocr.engine
            }
        };
        let confidence = finite_unit(raw.ocr.confidence).unwrap_or_else(|| {
            warn(&mut warnings, "ocr.confidence", raw.ocr.confidence);
            default.ocr.confidence
        });
        let min_chars = if (1..=100).contains(&raw.ocr.min_chars) {
            raw.ocr.min_chars
        } else {
            warn(&mut warnings, "ocr.min_chars", raw.ocr.min_chars);
            default.ocr.min_chars
        };
        let threads = if (1..=16).contains(&raw.ocr.threads) {
            raw.ocr.threads
        } else {
            warn(&mut warnings, "ocr.threads", raw.ocr.threads);
            default.ocr.threads
        };
        let det_limit_side_len = if (480..=1280).contains(&raw.ocr.det_limit_side_len) {
            raw.ocr.det_limit_side_len
        } else {
            warn(
                &mut warnings,
                "ocr.det_limit_side_len",
                raw.ocr.det_limit_side_len,
            );
            default.ocr.det_limit_side_len
        };

        let settle_ms = if raw.pipeline.settle_ms <= 10_000 {
            raw.pipeline.settle_ms
        } else {
            warn(&mut warnings, "pipeline.settle_ms", raw.pipeline.settle_ms);
            default.pipeline.settle_ms
        };
        let growth_settle_ms = if raw.pipeline.growth_settle_ms <= 10_000 {
            raw.pipeline.growth_settle_ms
        } else {
            warn(
                &mut warnings,
                "pipeline.growth_settle_ms",
                raw.pipeline.growth_settle_ms,
            );
            default.pipeline.growth_settle_ms
        };
        let similarity = finite_unit(raw.pipeline.similarity).unwrap_or_else(|| {
            warn(
                &mut warnings,
                "pipeline.similarity",
                raw.pipeline.similarity,
            );
            default.pipeline.similarity
        });
        let linger_ms = if raw.pipeline.linger_ms <= 60_000 {
            raw.pipeline.linger_ms
        } else {
            warn(&mut warnings, "pipeline.linger_ms", raw.pipeline.linger_ms);
            default.pipeline.linger_ms
        };
        let min_text_chars = if raw.pipeline.min_text_chars <= 100 {
            raw.pipeline.min_text_chars
        } else {
            warn(
                &mut warnings,
                "pipeline.min_text_chars",
                raw.pipeline.min_text_chars,
            );
            default.pipeline.min_text_chars
        };
        let filter_patterns = crate::filters::sanitize(
            raw.pipeline.filter_patterns,
            "pipeline.filter_patterns",
            &mut warnings,
        );
        let mut idle_enter_threshold = finite_unit(raw.pipeline.idle_enter_threshold)
            .unwrap_or_else(|| {
                warn(
                    &mut warnings,
                    "pipeline.idle_enter_threshold",
                    raw.pipeline.idle_enter_threshold,
                );
                default.pipeline.idle_enter_threshold
            });
        let mut idle_unlock_threshold = finite_unit(raw.pipeline.idle_unlock_threshold)
            .unwrap_or_else(|| {
                warn(
                    &mut warnings,
                    "pipeline.idle_unlock_threshold",
                    raw.pipeline.idle_unlock_threshold,
                );
                default.pipeline.idle_unlock_threshold
            });
        if idle_unlock_threshold <= idle_enter_threshold {
            warn_pair(
                &mut warnings,
                "pipeline.idle_unlock_threshold",
                idle_unlock_threshold,
                "pipeline.idle_enter_threshold",
                idle_enter_threshold,
            );
            idle_enter_threshold = default.pipeline.idle_enter_threshold;
            idle_unlock_threshold = default.pipeline.idle_unlock_threshold;
        }
        let idle_text_similarity =
            finite_unit(raw.pipeline.idle_text_similarity).unwrap_or_else(|| {
                warn(
                    &mut warnings,
                    "pipeline.idle_text_similarity",
                    raw.pipeline.idle_text_similarity,
                );
                default.pipeline.idle_text_similarity
            });
        let idle_passes = if (1..=10).contains(&raw.pipeline.idle_passes) {
            raw.pipeline.idle_passes
        } else {
            warn(
                &mut warnings,
                "pipeline.idle_passes",
                raw.pipeline.idle_passes,
            );
            default.pipeline.idle_passes
        };
        let idle_min_ms = if raw.pipeline.idle_min_ms <= 60_000 {
            raw.pipeline.idle_min_ms
        } else {
            warn(
                &mut warnings,
                "pipeline.idle_min_ms",
                raw.pipeline.idle_min_ms,
            );
            default.pipeline.idle_min_ms
        };
        let mut idle_sample_ms = if (200..=10_000).contains(&raw.pipeline.idle_sample_ms) {
            raw.pipeline.idle_sample_ms
        } else {
            warn(
                &mut warnings,
                "pipeline.idle_sample_ms",
                raw.pipeline.idle_sample_ms,
            );
            default.pipeline.idle_sample_ms
        };
        let mut idle_deep_sample_ms = if (500..=30_000).contains(&raw.pipeline.idle_deep_sample_ms)
        {
            raw.pipeline.idle_deep_sample_ms
        } else {
            warn(
                &mut warnings,
                "pipeline.idle_deep_sample_ms",
                raw.pipeline.idle_deep_sample_ms,
            );
            default.pipeline.idle_deep_sample_ms
        };
        if idle_deep_sample_ms < idle_sample_ms {
            warn_pair(
                &mut warnings,
                "pipeline.idle_deep_sample_ms",
                idle_deep_sample_ms,
                "pipeline.idle_sample_ms",
                idle_sample_ms,
            );
            idle_sample_ms = default.pipeline.idle_sample_ms;
            idle_deep_sample_ms = default.pipeline.idle_deep_sample_ms;
        }
        let idle_burst_samples = if (1..=64).contains(&raw.pipeline.idle_burst_samples) {
            raw.pipeline.idle_burst_samples
        } else {
            warn(
                &mut warnings,
                "pipeline.idle_burst_samples",
                raw.pipeline.idle_burst_samples,
            );
            default.pipeline.idle_burst_samples
        };

        let advance_mode = match raw.dialogue.advance_mode.as_str() {
            "auto" => AdvanceMode::Auto,
            "manual" => AdvanceMode::Manual,
            _ => {
                warn(
                    &mut warnings,
                    "dialogue.advance_mode",
                    &raw.dialogue.advance_mode,
                );
                default.dialogue.advance_mode
            }
        };
        let text_reveal = match raw.dialogue.text_reveal.as_str() {
            "typewriter" => TextRevealMode::Typewriter,
            "instant" => TextRevealMode::Instant,
            _ => {
                warn(
                    &mut warnings,
                    "dialogue.text_reveal",
                    &raw.dialogue.text_reveal,
                );
                default.dialogue.text_reveal
            }
        };
        let min_visible_ms = if raw.dialogue.min_visible_ms <= 10_000 {
            raw.dialogue.min_visible_ms
        } else {
            warn(
                &mut warnings,
                "dialogue.min_visible_ms",
                raw.dialogue.min_visible_ms,
            );
            default.dialogue.min_visible_ms
        };
        let max_pending_lines = if (1..=64).contains(&raw.dialogue.max_pending_lines) {
            raw.dialogue.max_pending_lines
        } else {
            warn(
                &mut warnings,
                "dialogue.max_pending_lines",
                raw.dialogue.max_pending_lines,
            );
            default.dialogue.max_pending_lines
        };

        let overlay_backend = match raw.overlay.backend.as_str() {
            "auto" => OverlayBackendKind::Auto,
            "layer-shell" => OverlayBackendKind::LayerShell,
            _ => {
                warn(&mut warnings, "overlay.backend", &raw.overlay.backend);
                default.overlay.backend
            }
        };
        let mode = match raw.overlay.mode.as_str() {
            "panel" => OverlayMode::Panel,
            "in_place" => OverlayMode::InPlace,
            _ => {
                warn(&mut warnings, "overlay.mode", &raw.overlay.mode);
                default.overlay.mode
            }
        };
        let in_place_grouping = match raw.overlay.in_place_grouping.as_str() {
            "nearby" => InPlaceGrouping::Nearby,
            "background" => InPlaceGrouping::Background,
            _ => {
                warn(
                    &mut warnings,
                    "overlay.in_place_grouping",
                    &raw.overlay.in_place_grouping,
                );
                default.overlay.in_place_grouping
            }
        };
        let placement = match raw.overlay.placement.as_str() {
            "below" => OverlayPlacement::Below,
            "above" => OverlayPlacement::Above,
            "overlay" => OverlayPlacement::Overlay,
            "manual" => OverlayPlacement::Manual,
            _ => {
                warn(&mut warnings, "overlay.placement", &raw.overlay.placement);
                default.overlay.position.placement
            }
        };
        let gap_px = if (0..=1000).contains(&raw.overlay.gap_px) {
            raw.overlay.gap_px
        } else {
            warn(&mut warnings, "overlay.gap_px", raw.overlay.gap_px);
            default.overlay.position.gap_px
        };
        let manual = match (raw.overlay.manual_x, raw.overlay.manual_y) {
            (Some(x), Some(y)) if (0..=100_000).contains(&x) && (0..=100_000).contains(&y) => {
                Some(ManualPosition { x, y })
            }
            (Some(x), Some(y)) => {
                warn(&mut warnings, "overlay.manual_position", format!("{x},{y}"));
                None
            }
            (Some(value), None) => {
                warn(&mut warnings, "overlay.manual_x", value);
                None
            }
            (None, Some(value)) => {
                warn(&mut warnings, "overlay.manual_y", value);
                None
            }
            (None, None) => None,
        };
        let placement = if placement == OverlayPlacement::Manual && manual.is_none() {
            warnings.push(
                "overlay.placement: `manual` needs manual_x and manual_y; using `below`".into(),
            );
            OverlayPlacement::Below
        } else {
            placement
        };
        let position = OverlayPosition {
            placement,
            gap_px,
            manual,
        };
        let mut style = default.overlay.style.clone();
        style.font_size = if raw.overlay.font_size.is_finite()
            && (6.0..=200.0).contains(&raw.overlay.font_size)
        {
            raw.overlay.font_size
        } else {
            warn(&mut warnings, "overlay.font_size", raw.overlay.font_size);
            style.font_size
        };
        style.font_family = match raw.overlay.font_family {
            Some(name) => {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    None
                } else if trimmed.chars().count() > 128 || trimmed.chars().any(char::is_control) {
                    warn(&mut warnings, "overlay.font_family", &name);
                    style.font_family.clone()
                } else {
                    Some(trimmed.to_owned())
                }
            }
            None => style.font_family.clone(),
        };
        style.text_align = match raw.overlay.text_align.as_str() {
            "left" => TextAlign::Left,
            "center" => TextAlign::Center,
            "right" => TextAlign::Right,
            _ => {
                warn(&mut warnings, "overlay.text_align", &raw.overlay.text_align);
                style.text_align
            }
        };
        style.max_width_px = if (100..=10_000).contains(&raw.overlay.max_width_px) {
            raw.overlay.max_width_px
        } else {
            warn(
                &mut warnings,
                "overlay.max_width_px",
                raw.overlay.max_width_px,
            );
            style.max_width_px
        };
        if let Some(max_lines) = raw.overlay.max_lines {
            warnings.push(format!(
                "overlay.max_lines: deprecated and ignored (`{max_lines}`); use overlay.slot_lines"
            ));
        }
        style.history_slots = if raw.overlay.history_slots <= 4 {
            raw.overlay.history_slots
        } else {
            warn(
                &mut warnings,
                "overlay.history_slots",
                raw.overlay.history_slots,
            );
            style.history_slots
        };
        style.slot_lines = if (1..=4).contains(&raw.overlay.slot_lines) {
            raw.overlay.slot_lines
        } else {
            warn(&mut warnings, "overlay.slot_lines", raw.overlay.slot_lines);
            style.slot_lines
        };
        style.previous_alpha = finite_unit(raw.overlay.previous_alpha).unwrap_or_else(|| {
            warn(
                &mut warnings,
                "overlay.previous_alpha",
                raw.overlay.previous_alpha,
            );
            style.previous_alpha
        });
        style.placeholder = match raw.overlay.placeholder.as_str() {
            "source" => PlaceholderMode::Source,
            "dots" => PlaceholderMode::Dots,
            "none" => PlaceholderMode::None,
            _ => {
                warn(
                    &mut warnings,
                    "overlay.placeholder",
                    &raw.overlay.placeholder,
                );
                style.placeholder
            }
        };
        style.padding =
            if raw.overlay.padding.is_finite() && (0.0..=100.0).contains(&raw.overlay.padding) {
                raw.overlay.padding
            } else {
                warn(&mut warnings, "overlay.padding", raw.overlay.padding);
                style.padding
            };
        style.corner_radius = if raw.overlay.corner_radius.is_finite()
            && (0.0..=100.0).contains(&raw.overlay.corner_radius)
        {
            raw.overlay.corner_radius
        } else {
            warn(
                &mut warnings,
                "overlay.corner_radius",
                raw.overlay.corner_radius,
            );
            style.corner_radius
        };
        style.text_color = Rgba::from_hex(&raw.overlay.text_color).unwrap_or_else(|_| {
            warn(&mut warnings, "overlay.text_color", &raw.overlay.text_color);
            style.text_color
        });
        style.background = Rgba::from_hex(&raw.overlay.background).unwrap_or_else(|_| {
            warn(&mut warnings, "overlay.background", &raw.overlay.background);
            style.background
        });

        let max_in_flight = if (1..=5).contains(&raw.translation.max_in_flight) {
            raw.translation.max_in_flight
        } else {
            warn(
                &mut warnings,
                "translation.max_in_flight",
                raw.translation.max_in_flight,
            );
            default.translation.max_in_flight
        };
        // The fallback chain. A config without the key migrates to the
        // historical single `openai` engine; unknown or duplicate kinds are
        // dropped with a warning; an emptied list falls back to the default.
        let engines = match &raw.translation.engines {
            Some(kinds) => {
                let mut parsed: Vec<EngineKind> = Vec::with_capacity(kinds.len());
                for value in kinds {
                    match value.parse::<EngineKind>() {
                        Ok(kind) if parsed.contains(&kind) => {
                            warnings.push(format!(
                                "translation.engines: duplicate engine `{value}`; keeping the first occurrence"
                            ));
                        }
                        Ok(kind) => parsed.push(kind),
                        Err(_) => {
                            warnings.push(format!(
                                "translation.engines: unknown engine kind `{value}`; dropped"
                            ));
                        }
                    }
                }
                if parsed.is_empty() {
                    warnings.push(
                        "translation.engines: no usable engines left; using the default chain"
                            .to_owned(),
                    );
                    default.translation.engines.clone()
                } else {
                    parsed
                }
            }
            None => default.translation.engines.clone(),
        };
        let ollama_host = raw
            .translation
            .ollama
            .as_ref()
            .map(|raw| raw.host.trim().trim_end_matches('/').to_owned())
            .filter(|host| !host.is_empty())
            .filter(|host| host.starts_with("http://") || host.starts_with("https://"))
            .unwrap_or_else(|| {
                if let Some(raw) = &raw.translation.ollama
                    && !raw.host.trim().is_empty()
                {
                    warn(&mut warnings, "translation.ollama.host", &raw.host);
                }
                default.translation.ollama.host.clone()
            });
        let ollama_model = raw
            .translation
            .ollama
            .as_ref()
            .map(|raw| raw.model.trim().to_owned())
            .unwrap_or_default();
        let ollama_stream = raw
            .translation
            .ollama
            .as_ref()
            .map(|raw| raw.stream)
            .unwrap_or(default.translation.ollama.stream);
        let deepl_api_key = raw
            .translation
            .deepl
            .as_ref()
            .and_then(|raw| raw.api_key.as_deref())
            .and_then(non_empty)
            .map(SecretString::new);
        let gigachat_model = raw
            .translation
            .gigachat
            .as_ref()
            .map(|raw| raw.model.trim().to_owned())
            .filter(|model| !model.is_empty())
            .unwrap_or_else(|| default.translation.gigachat.model.clone());
        let gigachat_auth_key = raw
            .translation
            .gigachat
            .as_ref()
            .and_then(|raw| raw.auth_key.as_deref())
            .and_then(non_empty)
            .map(SecretString::new);
        let (provider, provider_prefix) = match raw.translation.openai {
            Some(openai) => (openai, "translation.openai"),
            None => match raw.translation.deepseek {
                Some(legacy) => (RawOpenAi::from(legacy), "translation.deepseek"),
                None => (RawOpenAi::default(), "translation.openai"),
            },
        };
        let preset = match provider.preset.as_str() {
            "deepseek" => ProviderPreset::DeepSeek,
            "generic" => ProviderPreset::Generic,
            other => {
                warn(&mut warnings, &format!("{provider_prefix}.preset"), other);
                default.translation.openai.preset
            }
        };
        let base_url = non_empty(&provider.base_url)
            .map(|value| value.trim_end_matches('/').to_owned())
            .filter(|value| value.starts_with("http://") || value.starts_with("https://"))
            .unwrap_or_else(|| {
                warn(
                    &mut warnings,
                    &format!("{provider_prefix}.base_url"),
                    &provider.base_url,
                );
                default.translation.openai.base_url.clone()
            });
        let model = non_empty(&provider.model).unwrap_or_else(|| {
            warn(
                &mut warnings,
                &format!("{provider_prefix}.model"),
                &provider.model,
            );
            default.translation.openai.model.clone()
        });
        let context_lines = if provider.context_lines <= 10 {
            provider.context_lines
        } else {
            warn(
                &mut warnings,
                &format!("{provider_prefix}.context_lines"),
                provider.context_lines,
            );
            default.translation.openai.context_lines
        };
        let min_context_chars = if provider.min_context_chars <= 1000 {
            provider.min_context_chars
        } else {
            warn(
                &mut warnings,
                &format!("{provider_prefix}.min_context_chars"),
                provider.min_context_chars,
            );
            default.translation.openai.min_context_chars
        };
        let timeout_ms = if (500..=60_000).contains(&provider.timeout_ms) {
            provider.timeout_ms
        } else {
            warn(
                &mut warnings,
                &format!("{provider_prefix}.timeout_ms"),
                provider.timeout_ms,
            );
            default.translation.openai.timeout_ms
        };
        let extra_body = provider.extra_body.and_then(|value| {
            let value = value.trim().to_owned();
            if value.is_empty() {
                return None;
            }
            match serde_json::from_str::<serde_json::Value>(&value) {
                Ok(serde_json::Value::Object(_)) => Some(value),
                _ => {
                    warn(
                        &mut warnings,
                        &format!("{provider_prefix}.extra_body"),
                        &value,
                    );
                    None
                }
            }
        });
        let api_key = provider
            .api_key
            .and_then(|key| non_empty(&key))
            .map(SecretString::new);
        let stream = provider.stream;
        let api_key_required = provider.api_key_required;

        let config = Self {
            version: raw.version,
            active_profile: non_empty(&raw.active_profile).unwrap_or_else(|| "default".to_owned()),
            ui: UiConfig {
                language: ui_language,
            },
            general: GeneralConfig {
                source_language,
                target_language,
                game_notes: raw.general.game_notes.trim().to_owned(),
                translation_style,
            },
            capture: CaptureConfig {
                backend,
                fps,
                output,
                restore_token,
            },
            region,
            setup: SetupConfig {
                region_confirmed: raw.setup.region_confirmed,
                languages_confirmed: raw.setup.languages_confirmed,
            },
            ocr: OcrConfig {
                engine,
                confidence,
                min_chars,
                threads,
                det_limit_side_len,
                enhance_contrast: raw.ocr.enhance_contrast,
            },
            pipeline: PipelineConfig {
                settle_ms,
                growth_settle_ms,
                similarity,
                linger_ms,
                min_text_chars,
                filter_patterns,
                idle_enter_threshold,
                idle_unlock_threshold,
                idle_text_similarity,
                idle_passes,
                idle_min_ms,
                idle_sample_ms,
                idle_deep_sample_ms,
                idle_burst_samples,
            },
            dialogue: DialogueConfig {
                advance_mode,
                text_reveal,
                static_content_idle: raw.dialogue.static_content_idle.unwrap_or(true),
                min_visible_ms,
                max_pending_lines,
            },
            overlay: OverlayConfig {
                backend: overlay_backend,
                mode,
                in_place_grouping,
                position,
                style,
            },
            translation: TranslationConfig {
                max_in_flight,
                engines,
                openai: OpenAiConfig {
                    preset,
                    base_url,
                    model,
                    context_lines,
                    min_context_chars,
                    timeout_ms,
                    stream,
                    api_key_required,
                    extra_body,
                    api_key,
                },
                gigachat: GigaChatConfig {
                    auth_key: gigachat_auth_key,
                    model: gigachat_model,
                },
                ollama: OllamaConfig {
                    host: ollama_host,
                    model: ollama_model,
                    stream: ollama_stream,
                },
                deepl: DeeplConfig {
                    api_key: deepl_api_key,
                },
                google: GoogleConfig::default(),
                bergamot: BergamotConfig::default(),
            },
        };
        (config, warnings)
    }

    /// Rejects a programmatically modified config that would not be valid on
    /// disk. `load` already sanitizes user input, but `save` must not write
    /// invalid values.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.version != LEGACY_CONFIG_VERSION && self.version != CONFIG_VERSION {
            return Err(invalid(
                "version",
                format!("unsupported version {}", self.version),
            ));
        }
        validate_slug("active_profile", &self.active_profile)?;
        if self.general.target_language.trim().is_empty() {
            return Err(invalid("target_language", "must not be empty"));
        }
        if !(1..=10).contains(&self.capture.fps) {
            return Err(invalid(
                "capture.fps",
                format!("{} is outside 1..=10", self.capture.fps),
            ));
        }
        if !(0.0..=1.0).contains(&self.ocr.confidence) || !self.ocr.confidence.is_finite() {
            return Err(invalid(
                "ocr.confidence",
                format!("{} is outside 0..=1", self.ocr.confidence),
            ));
        }
        if !(1..=100).contains(&self.ocr.min_chars) {
            return Err(invalid(
                "ocr.min_chars",
                format!("{} is outside 1..=100", self.ocr.min_chars),
            ));
        }
        if !(1..=16).contains(&self.ocr.threads) {
            return Err(invalid(
                "ocr.threads",
                format!("{} is outside 1..=16", self.ocr.threads),
            ));
        }
        if !(480..=1280).contains(&self.ocr.det_limit_side_len) {
            return Err(invalid(
                "ocr.det_limit_side_len",
                format!("{} is outside 480..=1280", self.ocr.det_limit_side_len),
            ));
        }
        if self.pipeline.settle_ms > 10_000 {
            return Err(invalid("pipeline.settle_ms", "must be <= 10000"));
        }
        if self.pipeline.growth_settle_ms > 10_000 {
            return Err(invalid("pipeline.growth_settle_ms", "must be <= 10000"));
        }
        if !(0.0..=1.0).contains(&self.pipeline.similarity) || !self.pipeline.similarity.is_finite()
        {
            return Err(invalid(
                "pipeline.similarity",
                format!("{} is outside 0..=1", self.pipeline.similarity),
            ));
        }
        if self.pipeline.linger_ms > 60_000 {
            return Err(invalid("pipeline.linger_ms", "must be <= 60000"));
        }
        if self.pipeline.min_text_chars > 100 {
            return Err(invalid("pipeline.min_text_chars", "must be <= 100"));
        }
        crate::filters::validate(&self.pipeline.filter_patterns, "pipeline.filter_patterns")?;
        if !(0.0..=1.0).contains(&self.pipeline.idle_enter_threshold)
            || !self.pipeline.idle_enter_threshold.is_finite()
        {
            return Err(invalid(
                "pipeline.idle_enter_threshold",
                format!("{} is outside 0..=1", self.pipeline.idle_enter_threshold),
            ));
        }
        if !(0.0..=1.0).contains(&self.pipeline.idle_unlock_threshold)
            || !self.pipeline.idle_unlock_threshold.is_finite()
            || self.pipeline.idle_unlock_threshold <= self.pipeline.idle_enter_threshold
        {
            return Err(invalid(
                "pipeline.idle_unlock_threshold",
                format!(
                    "{} must be in 0..=1 and exceed idle_enter_threshold",
                    self.pipeline.idle_unlock_threshold
                ),
            ));
        }
        if !(0.0..=1.0).contains(&self.pipeline.idle_text_similarity)
            || !self.pipeline.idle_text_similarity.is_finite()
        {
            return Err(invalid(
                "pipeline.idle_text_similarity",
                format!("{} is outside 0..=1", self.pipeline.idle_text_similarity),
            ));
        }
        if !(1..=10).contains(&self.pipeline.idle_passes) {
            return Err(invalid(
                "pipeline.idle_passes",
                format!("{} is outside 1..=10", self.pipeline.idle_passes),
            ));
        }
        if self.pipeline.idle_min_ms > 60_000 {
            return Err(invalid("pipeline.idle_min_ms", "must be <= 60000"));
        }
        if !(200..=10_000).contains(&self.pipeline.idle_sample_ms) {
            return Err(invalid(
                "pipeline.idle_sample_ms",
                format!("{} is outside 200..=10000", self.pipeline.idle_sample_ms),
            ));
        }
        if !(500..=30_000).contains(&self.pipeline.idle_deep_sample_ms)
            || self.pipeline.idle_deep_sample_ms < self.pipeline.idle_sample_ms
        {
            return Err(invalid(
                "pipeline.idle_deep_sample_ms",
                format!(
                    "{} must be in 500..=30000 and not below idle_sample_ms",
                    self.pipeline.idle_deep_sample_ms
                ),
            ));
        }
        if !(1..=64).contains(&self.pipeline.idle_burst_samples) {
            return Err(invalid(
                "pipeline.idle_burst_samples",
                format!("{} is outside 1..=64", self.pipeline.idle_burst_samples),
            ));
        }
        if self.dialogue.min_visible_ms > 10_000 {
            return Err(invalid("dialogue.min_visible_ms", "must be <= 10000"));
        }
        if !(1..=64).contains(&self.dialogue.max_pending_lines) {
            return Err(invalid(
                "dialogue.max_pending_lines",
                format!("{} is outside 1..=64", self.dialogue.max_pending_lines),
            ));
        }
        self.overlay
            .position
            .validate()
            .map_err(|error| invalid("overlay.position", error.to_string()))?;
        self.overlay
            .style
            .validate()
            .map_err(|error| invalid("overlay.style", error.to_string()))?;
        if !(1..=5).contains(&self.translation.max_in_flight) {
            return Err(invalid(
                "translation.max_in_flight",
                format!("{} is outside 1..=5", self.translation.max_in_flight),
            ));
        }
        let provider = &self.translation.openai;
        if !provider.base_url.starts_with("http://") && !provider.base_url.starts_with("https://") {
            return Err(invalid(
                "translation.openai.base_url",
                "must start with http:// or https://",
            ));
        }
        if provider.base_url.trim().is_empty() {
            return Err(invalid("translation.openai.base_url", "must not be empty"));
        }
        if provider.model.trim().is_empty() {
            return Err(invalid("translation.openai.model", "must not be empty"));
        }
        if provider.context_lines > 10 {
            return Err(invalid("translation.openai.context_lines", "must be <= 10"));
        }
        if provider.min_context_chars > 1000 {
            return Err(invalid(
                "translation.openai.min_context_chars",
                "must be <= 1000",
            ));
        }
        if !(500..=60_000).contains(&provider.timeout_ms) {
            return Err(invalid(
                "translation.openai.timeout_ms",
                "must be in 500..=60000",
            ));
        }
        if let Some(extra_body) = &provider.extra_body {
            match serde_json::from_str::<serde_json::Value>(extra_body) {
                Ok(serde_json::Value::Object(_)) => {}
                _ => {
                    return Err(invalid(
                        "translation.openai.extra_body",
                        "must be a JSON object",
                    ));
                }
            }
        }
        if self.translation.engines.is_empty() {
            return Err(invalid(
                "translation.engines",
                "must list at least one engine",
            ));
        }
        let mut seen = Vec::new();
        for kind in &self.translation.engines {
            if seen.contains(kind) {
                return Err(invalid(
                    "translation.engines",
                    format!("engine `{kind}` is listed twice"),
                ));
            }
            seen.push(*kind);
        }
        let ollama = &self.translation.ollama;
        if ollama.host.trim().is_empty()
            || (!ollama.host.starts_with("http://") && !ollama.host.starts_with("https://"))
        {
            return Err(invalid(
                "translation.ollama.host",
                "must start with http:// or https://",
            ));
        }
        if self.translation.engines.contains(&EngineKind::Ollama) && ollama.model.trim().is_empty()
        {
            return Err(invalid(
                "translation.ollama.model",
                "must not be empty while the ollama engine is enabled",
            ));
        }
        if self.translation.engines.contains(&EngineKind::GigaChat)
            && self.translation.gigachat.model.trim().is_empty()
        {
            return Err(invalid(
                "translation.gigachat.model",
                "must not be empty while the gigachat engine is enabled",
            ));
        }
        Ok(())
    }

    pub fn to_toml_string(&self) -> Result<String, ConfigError> {
        self.validate()?;
        toml::to_string_pretty(self).map_err(|error| ConfigError::Serialize(error.to_string()))
    }

    /// Atomically writes the config with owner-only permissions. The temp file
    /// lives in the same directory, so `rename` is atomic on the same
    /// filesystem.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), ConfigError> {
        let text = self.to_toml_string()?;
        save_toml_atomic(path.as_ref(), &text)
    }

    /// Loads a config, falling back to defaults on read/parse errors. The
    /// malformed file is never overwritten by this call.
    pub fn load(path: impl AsRef<Path>) -> LoadedConfig {
        let path = path.as_ref().to_path_buf();
        match fs::read_to_string(&path) {
            Ok(text) => match Self::parse_str(&text) {
                Ok((config, warnings)) => LoadedConfig {
                    config,
                    warnings,
                    path,
                },
                Err(error) => LoadedConfig {
                    config: Self::default(),
                    warnings: vec![format!("{}: {error}", path.display())],
                    path,
                },
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => LoadedConfig {
                config: Self::default(),
                warnings: Vec::new(),
                path,
            },
            Err(error) => LoadedConfig {
                config: Self::default(),
                warnings: vec![format!(
                    "{}: could not read config: {error}",
                    path.display()
                )],
                path,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LoadedConfig {
    pub config: Config,
    pub warnings: Vec<String>,
    pub path: PathBuf,
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("could not parse config: {0}")]
    Parse(String),
    #[error("could not serialize config: {0}")]
    Serialize(String),
    #[error("could not write config: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid config value for {field}: {message}")]
    InvalidValue {
        field: &'static str,
        message: String,
    },
}

fn invalid(field: &'static str, message: impl Display) -> ConfigError {
    ConfigError::InvalidValue {
        field,
        message: message.to_string(),
    }
}

fn warn(warnings: &mut Vec<String>, field: &str, value: impl Display) {
    warnings.push(format!("{field}: invalid value `{value}`; using default"));
}

/// Reports a pair of related fields that are individually valid but
/// inconsistent with each other; both fall back to their defaults.
fn warn_pair(
    warnings: &mut Vec<String>,
    field: &str,
    value: impl Display,
    other_field: &str,
    other_value: impl Display,
) {
    warnings.push(format!(
        "{field}: value `{value}` conflicts with {other_field} `{other_value}`; using defaults for both"
    ));
}

fn warn_region(warnings: &mut Vec<String>, region: &RawRegion, error: GeometryError) {
    warnings.push(format!(
        "region: invalid value x={} y={} w={} h={}: {error}; using default",
        region.x, region.y, region.w, region.h
    ));
}

pub(crate) fn parse_cutouts(cutouts: &[RawCutout]) -> Result<Vec<Cutout>, CutoutError> {
    cutouts
        .iter()
        .map(|cutout| {
            Cutout::new(cutout.x, cutout.y, cutout.w, cutout.h).map_err(CutoutError::from)
        })
        .collect()
}

pub(crate) fn warn_cutouts(warnings: &mut Vec<String>, field: &str, error: CutoutError) {
    warnings.push(format!(
        "{field}: invalid cutouts: {error}; ignoring cutouts"
    ));
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// Profile slugs are stable file stems and control-protocol identifiers.
/// They are limited to lowercase ASCII letters, digits, and `-`, and may not
/// begin or end with `-`.
pub fn is_valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 64
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && slug
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn validate_slug(field: &'static str, slug: &str) -> Result<(), ConfigError> {
    if is_valid_slug(slug) {
        Ok(())
    } else {
        Err(invalid(
            field,
            "must be 1..=64 lowercase ASCII letters, digits, or '-' (not at the ends)",
        ))
    }
}

fn finite_unit(value: f32) -> Option<f32> {
    if value.is_finite() && (0.0..=1.0).contains(&value) {
        Some(value)
    } else {
        None
    }
}

#[cfg(unix)]
fn create_config_dir(path: &Path) -> Result<(), ConfigError> {
    use std::os::unix::fs::DirBuilderExt;
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true).mode(0o700);
    builder.create(path).map_err(ConfigError::Io)
}

#[cfg(not(unix))]
fn create_config_dir(path: &Path) -> Result<(), ConfigError> {
    fs::create_dir_all(path).map_err(ConfigError::Io)
}

/// Atomically writes a TOML document with owner-only permissions. The
/// temporary file lives in the destination directory, so `rename` is atomic
/// on the same filesystem. Shared by the global config and profile files.
pub(crate) fn save_toml_atomic(path: &Path, text: &str) -> Result<(), ConfigError> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    create_config_dir(parent)?;

    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("config.toml");
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let temp_path = parent.join(format!(".{file_name}.tmp.{}.{nonce}", std::process::id()));

    let result = (|| -> Result<(), ConfigError> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp_path).map_err(ConfigError::Io)?;
        use std::io::Write;
        file.write_all(text.as_bytes()).map_err(ConfigError::Io)?;
        file.sync_all().map_err(ConfigError::Io)?;
        drop(file);
        fs::rename(&temp_path, path).map_err(ConfigError::Io)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))
                .map_err(ConfigError::Io)?;
        }
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}

#[derive(Debug, Deserialize)]
#[serde(default)]
struct RawConfig {
    version: u32,
    active_profile: String,
    ui: RawUi,
    general: RawGeneral,
    capture: RawCapture,
    region: RawRegion,
    setup: RawSetup,
    ocr: RawOcr,
    pipeline: RawPipeline,
    dialogue: RawDialogue,
    overlay: RawOverlay,
    translation: RawTranslation,
}

impl Default for RawConfig {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            active_profile: "default".to_owned(),
            ui: RawUi::default(),
            general: RawGeneral::default(),
            capture: RawCapture::default(),
            region: RawRegion::default(),
            setup: RawSetup::default(),
            ocr: RawOcr::default(),
            pipeline: RawPipeline::default(),
            dialogue: RawDialogue::default(),
            overlay: RawOverlay::default(),
            translation: RawTranslation::default(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
struct RawUi {
    language: String,
}

impl Default for RawUi {
    fn default() -> Self {
        Self {
            language: "system".into(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
struct RawGeneral {
    source_language: String,
    target_language: String,
    game_notes: String,
    translation_style: String,
}

impl Default for RawGeneral {
    fn default() -> Self {
        Self {
            source_language: "auto".into(),
            target_language: "ru".into(),
            game_notes: String::new(),
            translation_style: "neutral".into(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
struct RawCapture {
    backend: String,
    fps: u8,
    output: Option<String>,
    restore_token: Option<String>,
}

impl Default for RawCapture {
    fn default() -> Self {
        Self {
            backend: "auto".into(),
            fps: 4,
            output: None,
            restore_token: None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub(crate) struct RawCutout {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Default for RawCutout {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
struct RawRegion {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    cutouts: Vec<RawCutout>,
}

impl Default for RawRegion {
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

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawSetup {
    region_confirmed: bool,
    languages_confirmed: bool,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
struct RawOcr {
    engine: String,
    confidence: f32,
    min_chars: usize,
    threads: usize,
    det_limit_side_len: u32,
    enhance_contrast: bool,
}

impl Default for RawOcr {
    fn default() -> Self {
        Self {
            engine: "ppocr-v6".into(),
            confidence: 0.5,
            min_chars: 2,
            threads: 2,
            det_limit_side_len: 960,
            enhance_contrast: false,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
struct RawPipeline {
    settle_ms: u64,
    growth_settle_ms: u64,
    similarity: f32,
    linger_ms: u64,
    min_text_chars: usize,
    filter_patterns: Vec<String>,
    idle_enter_threshold: f32,
    idle_unlock_threshold: f32,
    idle_text_similarity: f32,
    idle_passes: u32,
    idle_min_ms: u64,
    idle_sample_ms: u64,
    idle_deep_sample_ms: u64,
    idle_burst_samples: u32,
}

impl Default for RawPipeline {
    fn default() -> Self {
        let pipeline = PipelineConfig::default();
        Self {
            settle_ms: pipeline.settle_ms,
            growth_settle_ms: pipeline.growth_settle_ms,
            similarity: pipeline.similarity,
            linger_ms: pipeline.linger_ms,
            min_text_chars: pipeline.min_text_chars,
            filter_patterns: pipeline.filter_patterns,
            idle_enter_threshold: pipeline.idle_enter_threshold,
            idle_unlock_threshold: pipeline.idle_unlock_threshold,
            idle_text_similarity: pipeline.idle_text_similarity,
            idle_passes: pipeline.idle_passes,
            idle_min_ms: pipeline.idle_min_ms,
            idle_sample_ms: pipeline.idle_sample_ms,
            idle_deep_sample_ms: pipeline.idle_deep_sample_ms,
            idle_burst_samples: pipeline.idle_burst_samples,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
struct RawDialogue {
    advance_mode: String,
    text_reveal: String,
    /// `None` means the key was absent. New and unset profiles default to on;
    /// an explicit `false` stays off.
    static_content_idle: Option<bool>,
    min_visible_ms: u64,
    max_pending_lines: usize,
}

impl Default for RawDialogue {
    fn default() -> Self {
        let dialogue = DialogueConfig::default();
        Self {
            advance_mode: dialogue.advance_mode.as_str().into(),
            text_reveal: dialogue.text_reveal.as_str().into(),
            static_content_idle: None,
            min_visible_ms: dialogue.min_visible_ms,
            max_pending_lines: dialogue.max_pending_lines,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
struct RawOverlay {
    backend: String,
    mode: String,
    in_place_grouping: String,
    placement: String,
    gap_px: i32,
    manual_x: Option<i32>,
    manual_y: Option<i32>,
    font_size: f32,
    font_family: Option<String>,
    text_align: String,
    max_width_px: u32,
    /// Deprecated: replaced by `slot_lines`.
    max_lines: Option<u32>,
    history_slots: u32,
    slot_lines: u32,
    previous_alpha: f32,
    placeholder: String,
    padding: f32,
    corner_radius: f32,
    text_color: String,
    background: String,
}

impl Default for RawOverlay {
    fn default() -> Self {
        let style = OverlayStyle::default();
        let position = OverlayPosition::default();
        Self {
            backend: "auto".into(),
            mode: OverlayMode::Panel.as_str().into(),
            in_place_grouping: InPlaceGrouping::default().as_str().into(),
            placement: position.placement.as_str().into(),
            gap_px: position.gap_px,
            manual_x: None,
            manual_y: None,
            font_size: style.font_size,
            font_family: style.font_family,
            text_align: style.text_align.as_str().into(),
            max_width_px: style.max_width_px,
            max_lines: None,
            history_slots: style.history_slots,
            slot_lines: style.slot_lines,
            previous_alpha: style.previous_alpha,
            placeholder: style.placeholder.as_str().into(),
            padding: style.padding,
            corner_radius: style.corner_radius,
            text_color: style.text_color.to_hex(),
            background: style.background.to_hex(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
struct RawTranslation {
    max_in_flight: usize,
    /// Ordered fallback chain. A config without the key migrates to the
    /// historical single `openai` engine.
    engines: Option<Vec<String>>,
    openai: Option<RawOpenAi>,
    ollama: Option<RawOllama>,
    deepl: Option<RawDeepl>,
    gigachat: Option<RawGigaChat>,
    /// Reserved; parsed so an unknown-key future stays forward-compatible.
    google: Option<toml::Table>,
    /// Reserved; parsed so an unknown-key future stays forward-compatible.
    bergamot: Option<toml::Table>,
    /// Legacy section; read and migrated on save.
    deepseek: Option<RawDeepSeek>,
}

impl Default for RawTranslation {
    fn default() -> Self {
        Self {
            max_in_flight: TranslationConfig::default().max_in_flight,
            engines: None,
            openai: None,
            ollama: None,
            deepl: None,
            gigachat: None,
            google: None,
            bergamot: None,
            deepseek: None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
struct RawOllama {
    host: String,
    model: String,
    stream: bool,
}

impl Default for RawOllama {
    fn default() -> Self {
        let config = OllamaConfig::default();
        Self {
            host: config.host,
            model: config.model,
            stream: config.stream,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawDeepl {
    api_key: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
struct RawGigaChat {
    auth_key: Option<String>,
    model: String,
}

impl Default for RawGigaChat {
    fn default() -> Self {
        let config = GigaChatConfig::default();
        Self {
            auth_key: config.auth_key.map(|key| key.expose().to_owned()),
            model: config.model,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
struct RawOpenAi {
    preset: String,
    base_url: String,
    model: String,
    context_lines: usize,
    min_context_chars: usize,
    timeout_ms: u64,
    stream: bool,
    api_key_required: bool,
    extra_body: Option<String>,
    api_key: Option<String>,
}

impl Default for RawOpenAi {
    fn default() -> Self {
        let provider = OpenAiConfig::default();
        Self {
            preset: "deepseek".into(),
            base_url: provider.base_url,
            model: provider.model,
            context_lines: provider.context_lines,
            min_context_chars: provider.min_context_chars,
            timeout_ms: provider.timeout_ms,
            stream: provider.stream,
            api_key_required: provider.api_key_required,
            extra_body: provider.extra_body,
            api_key: provider.api_key.map(|key| key.expose().to_owned()),
        }
    }
}

impl From<RawDeepSeek> for RawOpenAi {
    fn from(legacy: RawDeepSeek) -> Self {
        let provider = OpenAiConfig::default();
        Self {
            preset: "deepseek".into(),
            base_url: provider.base_url,
            model: legacy.model,
            context_lines: legacy.context_lines,
            min_context_chars: legacy.min_context_chars,
            timeout_ms: legacy.timeout_ms,
            stream: provider.stream,
            api_key_required: provider.api_key_required,
            extra_body: provider.extra_body,
            api_key: legacy.api_key,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
struct RawDeepSeek {
    model: String,
    context_lines: usize,
    min_context_chars: usize,
    timeout_ms: u64,
    api_key: Option<String>,
}

impl Default for RawDeepSeek {
    fn default() -> Self {
        Self {
            model: "deepseek-flash".into(),
            context_lines: 3,
            min_context_chars: 20,
            timeout_ms: 5000,
            api_key: None,
        }
    }
}
