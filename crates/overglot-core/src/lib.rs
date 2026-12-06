//! Domain types and backend contracts shared by every overglot crate.
//!
//! This crate deliberately has no dependency on a compositor, OCR engine, or
//! translation provider. Capture, OCR, translation, and overlay crates
//! implement the traits defined here; the pipeline in `overglot-app` only sees
//! frames, text, and overlay commands.
#![forbid(unsafe_code)]

mod capture;
mod color;
mod credentials;
mod frame;
mod geometry;
mod history;
mod language;
mod ocr;
mod overlay;
mod secret;
mod status;
mod translation;
mod wake;

pub use capture::{CaptureBackend, CaptureError, CaptureInfo, CaptureRequest, FrameSource};
pub use color::{ColorError, Rgba};
pub use credentials::{
    CredentialOrigin, DEEPSEEK_API_KEY_ENV, GIGACHAT_AUTH_KEY_ENV, GIGACHAT_CREDENTIALS_ENV,
    TRANSLATION_API_KEY_ENV, environment_key, environment_key_with, resolve_key, resolve_key_with,
};
pub use frame::{Frame, FrameError};
pub use geometry::{
    Cutout, CutoutError, GeometryError, MIN_REGION_HEIGHT_PX, MIN_REGION_WIDTH_PX, PixelRect,
    Region,
};
pub use history::{HistoryEntry, HistoryState};
pub use language::{Language, SourceLanguage, SourceLanguageError, text_matches_target_language};
pub use ocr::{OcrBlock, OcrEngine, OcrError, OcrOutcome};
pub use overlay::{
    AdvanceMode, InPlaceBlock, InPlaceContent, InPlaceGrouping, ManualPosition, OutputInfo,
    OverlayBackend, OverlayError, OverlayEvent, OverlayHandle, OverlayMode, OverlayPlacement,
    OverlayPosition, OverlayRequest, OverlayStyle, PanelContent, PanelEntry, PanelEntryKind,
    PlaceholderMode, TextAlign, TextRevealMode,
};
pub use secret::{RedactingWriter, RedactionRegistry, SecretString};
pub use status::{Stage, StatusEvent};
pub use translation::{
    ContextLine, EngineKind, EngineKindError, LanguagePair, TranslationContext,
    TranslationDeltaSink, TranslationError, TranslationRequest, TranslationStyle,
    TranslationStyleError, Translator, infer_source_language,
};
pub use wake::{Wake, WakingSender};

/// The version reported by the application and its crates.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
