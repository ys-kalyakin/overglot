use thiserror::Error;

use crate::{Frame, Language};

/// The result of one OCR pass.
#[derive(Clone, Debug, PartialEq)]
pub enum OcrOutcome {
    Text {
        text: String,
        confidence: f32,
        language: Language,
    },
    NoText,
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum OcrError {
    #[error("recognized text is empty after trimming")]
    EmptyText,
    #[error("confidence must be finite and inside 0..=1")]
    InvalidConfidence,
    #[error("OCR model is unavailable: {0}")]
    ModelUnavailable(String),
    #[error("OCR inference failed: {0}")]
    Inference(String),
    #[error("invalid OCR frame: {0}")]
    InvalidFrame(String),
    #[error("invalid OCR configuration: {0}")]
    Config(String),
}

impl OcrOutcome {
    pub fn from_text(
        text: impl Into<String>,
        confidence: f32,
        language: Language,
    ) -> Result<Self, OcrError> {
        let text = text.into();
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(OcrError::EmptyText);
        }
        if !confidence.is_finite() || !(0.0..=1.0).contains(&confidence) {
            return Err(OcrError::InvalidConfidence);
        }
        Ok(Self::Text {
            text: trimmed.to_owned(),
            confidence,
            language,
        })
    }

    pub fn is_text(&self) -> bool {
        matches!(self, Self::Text { .. })
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text { text, .. } => Some(text),
            Self::NoText => None,
        }
    }

    pub fn confidence(&self) -> Option<f32> {
        match self {
            Self::Text { confidence, .. } => Some(*confidence),
            Self::NoText => None,
        }
    }

    pub fn language(&self) -> Option<Language> {
        match self {
            Self::Text { language, .. } => Some(*language),
            Self::NoText => None,
        }
    }
}

/// A local OCR engine. Implementations must be safe to share between the
/// pipeline and diagnostics; they may serialize work internally.
pub trait OcrEngine: Send + Sync {
    fn name(&self) -> &str;

    /// Compiles the inference plan for a region shape. Called once at startup
    /// for the configured region size.
    fn warmup(&self, width: u32, height: u32) -> Result<(), OcrError>;

    fn recognize(&self, frame: &Frame) -> Result<OcrOutcome, OcrError>;
}
