use crate::Language;

/// The pipeline stage that produced a status event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Capture,
    Ocr,
    Translation,
    Overlay,
    Pipeline,
    Settings,
}

/// Status shared by the tray, diagnostics, and tests. It never carries raw
/// subtitle text or credentials, only sizes and outcomes.
#[derive(Clone, Debug, PartialEq)]
pub enum StatusEvent {
    Idle,
    Capturing {
        backend: String,
    },
    NoText,
    Ocr {
        language: Language,
        confidence: f32,
        chars: usize,
        duration_ms: u64,
    },
    Translating {
        chars: usize,
        generation: u64,
    },
    Showing {
        chars: usize,
    },
    Paused,
    Error {
        stage: Stage,
        message: String,
    },
}
