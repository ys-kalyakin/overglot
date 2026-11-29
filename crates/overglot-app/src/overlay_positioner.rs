//! App-side positioning policy shared by the runtime and the settings window.

use std::sync::{Arc, Mutex};

use overglot_core::{OverlayPosition, OverlayStyle, PanelContent, PanelEntry, PixelRect};
use overglot_overlay::positioner::{
    PositionOutcome, PositionRequest, PositionSession, PositionerError,
};

/// State the runtime shares with an open settings window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PositionUiState {
    pub active: bool,
    /// Incremented after a confirmed position is saved.
    pub revision: u64,
    pub status: Option<String>,
}

pub type SharedPositionUiState = Arc<Mutex<PositionUiState>>;

pub fn new_position_state() -> SharedPositionUiState {
    Arc::new(Mutex::new(PositionUiState::default()))
}

pub fn mark_position_active(state: &mut PositionUiState, status: impl Into<String>) {
    state.active = true;
    state.status = Some(status.into());
}

pub fn mark_position_finished(state: &mut PositionUiState, saved: bool, status: impl Into<String>) {
    state.active = false;
    if saved {
        state.revision = state.revision.saturating_add(1);
    }
    state.status = Some(status.into());
}

/// A positioning session the runtime can poll without depending on Wayland in
/// tests.
pub trait ActivePositioner {
    fn try_result(&mut self) -> Option<Result<PositionOutcome, PositionerError>>;
    fn cancel(&mut self);
}

impl ActivePositioner for PositionSession {
    fn try_result(&mut self) -> Option<Result<PositionOutcome, PositionerError>> {
        PositionSession::try_result(self)
    }

    fn cancel(&mut self) {
        PositionSession::cancel(self);
    }
}

/// A representative panel used when the positioning session is opened while
/// no translation is visible.
pub fn sample_panel(style: &OverlayStyle) -> PanelContent {
    let total = style.history_slots.saturating_add(1) as usize;
    const SAMPLES: [&str; 5] = [
        "Предыдущая строка истории.",
        "Ещё одна строка перевода.",
        "Строка для проверки переноса.",
        "Перевод загружается…",
        "Привет, мир! Это проверка оверлея.",
    ];
    let mut entries = Vec::with_capacity(total);
    for index in 0..total {
        let text = SAMPLES[index.min(SAMPLES.len() - 1)];
        if index + 1 == total {
            entries.push(PanelEntry::current(text));
        } else {
            entries.push(PanelEntry::previous(text));
        }
    }
    PanelContent::new(entries)
}

pub fn request(
    output: overglot_core::OutputInfo,
    region: PixelRect,
    style: OverlayStyle,
    position: OverlayPosition,
    panel: PanelContent,
    language: overglot_i18n::Language,
) -> Result<PositionRequest, PositionerError> {
    Ok(PositionRequest::new(output, region, style, position, panel)?.with_language(language))
}
