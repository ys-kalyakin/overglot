use overglot_i18n::{Key, Language};
use overglot_ocr::models::{ModelError, ModelStatus};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelUiState {
    Unknown,
    Missing,
    Partial,
    Corrupt {
        file: String,
    },
    Ready,
    Downloading {
        file: String,
        done: u64,
        total: Option<u64>,
    },
    Removing,
    Error(String),
}

impl ModelUiState {
    pub fn label(&self, language: Language) -> String {
        match self {
            Self::Unknown => Key::ModelUnknown.text(language).to_owned(),
            Self::Missing => Key::ModelMissing.text(language).to_owned(),
            Self::Partial => Key::ModelPartial.text(language).to_owned(),
            Self::Corrupt { file } => Key::ModelCorrupt.format(language, &[("file", file)]),
            Self::Ready => Key::ModelReady.text(language).to_owned(),
            Self::Downloading { file, done, total } => {
                let percent = total
                    .filter(|total| *total > 0)
                    .map(|total| format!(" ({}%)", done.saturating_mul(100) / total))
                    .unwrap_or_default();
                let file = if file == "preparing" {
                    Key::ModelPreparing.text(language)
                } else {
                    file
                };
                Key::ModelDownloading.format(language, &[("file", file), ("percent", &percent)])
            }
            Self::Removing => Key::ModelRemoving.text(language).to_owned(),
            Self::Error(error) => Key::ModelError.format(language, &[("error", error)]),
        }
    }

    pub fn progress(&self) -> Option<f32> {
        match self {
            Self::Downloading {
                done,
                total: Some(total),
                ..
            } if *total > 0 => Some((*done as f32 / *total as f32).clamp(0.0, 1.0)),
            _ => None,
        }
    }
}

/// UI state machine for OCR model management. The actual file work happens in
/// a worker; this type only validates transitions and exposes labels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelUi {
    state: ModelUiState,
}

impl Default for ModelUi {
    fn default() -> Self {
        Self {
            state: ModelUiState::Unknown,
        }
    }
}

impl ModelUi {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> &ModelUiState {
        &self.state
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.state,
            ModelUiState::Downloading { .. } | ModelUiState::Removing
        )
    }

    pub fn can_download(&self) -> bool {
        matches!(
            self.state,
            ModelUiState::Missing
                | ModelUiState::Partial
                | ModelUiState::Corrupt { .. }
                | ModelUiState::Error(_)
        )
    }

    pub fn can_remove(&self) -> bool {
        matches!(
            self.state,
            ModelUiState::Ready | ModelUiState::Partial | ModelUiState::Corrupt { .. }
        )
    }

    /// Applies a status read from the model manager while no worker is running.
    pub fn refresh(&mut self, status: &ModelStatus) {
        if self.is_busy() {
            return;
        }
        self.state = match status {
            ModelStatus::Missing => ModelUiState::Missing,
            ModelStatus::Partial => ModelUiState::Partial,
            ModelStatus::Ready => ModelUiState::Ready,
            ModelStatus::Corrupt { file } => ModelUiState::Corrupt { file: file.clone() },
        };
    }

    pub fn begin_download(&mut self) -> bool {
        if !self.can_download() && !matches!(self.state, ModelUiState::Unknown) {
            return false;
        }
        self.state = ModelUiState::Downloading {
            file: "preparing".into(),
            done: 0,
            total: None,
        };
        true
    }

    pub fn progress(&mut self, file: String, done: u64, total: Option<u64>) {
        if let ModelUiState::Downloading {
            file: current,
            done: current_done,
            total: current_total,
        } = &mut self.state
        {
            *current = file;
            *current_done = done;
            *current_total = total;
        }
    }

    pub fn download_finished(&mut self, result: &Result<(), ModelError>) {
        if !matches!(self.state, ModelUiState::Downloading { .. }) {
            return;
        }
        self.state = match result {
            Ok(()) => ModelUiState::Ready,
            Err(error) => ModelUiState::Error(error.to_string()),
        };
    }

    pub fn begin_remove(&mut self) -> bool {
        if !self.can_remove() {
            return false;
        }
        self.state = ModelUiState::Removing;
        true
    }

    pub fn remove_finished(&mut self, result: &Result<(), ModelError>) {
        if !matches!(self.state, ModelUiState::Removing) {
            return;
        }
        self.state = match result {
            Ok(()) => ModelUiState::Missing,
            Err(error) => ModelUiState::Error(error.to_string()),
        };
    }

    pub fn set_error(&mut self, error: impl Into<String>) {
        self.state = ModelUiState::Error(error.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manager_status_maps_to_ui_states() {
        let mut ui = ModelUi::new();
        ui.refresh(&ModelStatus::Missing);
        assert_eq!(ui.state(), &ModelUiState::Missing);
        ui.refresh(&ModelStatus::Partial);
        assert_eq!(ui.state(), &ModelUiState::Partial);
        ui.refresh(&ModelStatus::Corrupt {
            file: "det.onnx".into(),
        });
        assert_eq!(
            ui.state(),
            &ModelUiState::Corrupt {
                file: "det.onnx".into()
            }
        );
        ui.refresh(&ModelStatus::Ready);
        assert_eq!(ui.state(), &ModelUiState::Ready);
    }

    #[test]
    fn download_reports_progress_and_finishes_ready() {
        let mut ui = ModelUi::new();
        ui.refresh(&ModelStatus::Missing);
        assert!(ui.begin_download());
        assert!(ui.is_busy());
        assert!(!ui.can_download());

        ui.progress("det.onnx".into(), 50, Some(100));
        assert_eq!(
            ui.state(),
            &ModelUiState::Downloading {
                file: "det.onnx".into(),
                done: 50,
                total: Some(100)
            }
        );
        assert_eq!(ui.state().progress(), Some(0.5));

        ui.download_finished(&Ok(()));
        assert_eq!(ui.state(), &ModelUiState::Ready);
        assert!(!ui.is_busy());
        assert!(ui.can_remove());
    }

    #[test]
    fn model_labels_are_localized() {
        assert_eq!(
            ModelUiState::Ready.label(Language::Russian),
            "OCR-модели готовы"
        );
        assert_eq!(
            ModelUiState::Ready.label(Language::English),
            "OCR models are ready"
        );
        assert_eq!(
            ModelUiState::Error("boom".into()).label(Language::English),
            "Model error: boom"
        );
        assert_eq!(
            ModelUiState::Corrupt {
                file: "det.onnx".into()
            }
            .label(Language::Russian),
            "Файл модели повреждён: det.onnx"
        );
    }

    #[test]
    fn failed_download_shows_an_error() {
        let mut ui = ModelUi::new();
        ui.refresh(&ModelStatus::Missing);
        ui.begin_download();
        ui.download_finished(&Err(ModelError::Offline));
        assert!(matches!(ui.state(), ModelUiState::Error(_)));
        assert!(ui.can_download());
    }

    #[test]
    fn remove_transitions_to_missing() {
        let mut ui = ModelUi::new();
        ui.refresh(&ModelStatus::Ready);
        assert!(ui.begin_remove());
        assert!(!ui.can_remove());
        ui.remove_finished(&Ok(()));
        assert_eq!(ui.state(), &ModelUiState::Missing);
    }

    #[test]
    fn invalid_transitions_are_ignored() {
        let mut ui = ModelUi::new();
        ui.refresh(&ModelStatus::Ready);
        assert!(!ui.begin_download());
        ui.progress("x".into(), 1, Some(2));
        assert_eq!(ui.state(), &ModelUiState::Ready);
        ui.remove_finished(&Ok(()));
        assert_eq!(ui.state(), &ModelUiState::Ready);
    }

    #[test]
    fn busy_state_ignores_refresh() {
        let mut ui = ModelUi::new();
        ui.refresh(&ModelStatus::Missing);
        ui.begin_download();
        ui.refresh(&ModelStatus::Ready);
        assert!(matches!(ui.state(), ModelUiState::Downloading { .. }));
    }
}
