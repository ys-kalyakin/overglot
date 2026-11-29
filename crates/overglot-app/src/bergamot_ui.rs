//! UI state machine for Bergamot model-package management, mirroring the OCR
//! `ModelUi`. The file work happens in a worker thread; this type validates
//! transitions and exposes labels.

use std::path::{Path, PathBuf};

use overglot_bergamot::{BergamotModelError, BergamotModels, PackageStatus};
use overglot_i18n::{Key, Language};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BergamotUiState {
    Unknown,
    /// The catalog publishes no package or pivot plan for the pair.
    Unavailable {
        pair: String,
    },
    /// The pair has no installed package.
    Missing {
        pair: String,
    },
    /// The pair's package is incomplete.
    Partial {
        pair: String,
    },
    Corrupt {
        pair: String,
        file: String,
    },
    Ready {
        pair: String,
    },
    Downloading {
        pair: String,
        file: String,
        done: u64,
        total: Option<u64>,
    },
    Removing {
        pair: String,
    },
    Error(String),
}

impl BergamotUiState {
    pub fn pair(&self) -> Option<&str> {
        match self {
            Self::Unavailable { pair }
            | Self::Missing { pair }
            | Self::Partial { pair }
            | Self::Corrupt { pair, .. }
            | Self::Ready { pair }
            | Self::Downloading { pair, .. }
            | Self::Removing { pair } => Some(pair),
            _ => None,
        }
    }

    pub fn label(&self, language: Language) -> String {
        match self {
            Self::Unknown => Key::BergamotUnknown.text(language).to_owned(),
            Self::Unavailable { pair } => {
                Key::BergamotModelUnavailable.format(language, &[("pair", pair)])
            }
            Self::Missing { pair } => Key::BergamotModelMissing.format(language, &[("pair", pair)]),
            Self::Partial { pair } => Key::BergamotModelPartial.format(language, &[("pair", pair)]),
            Self::Corrupt { pair, file } => {
                Key::BergamotModelCorrupt.format(language, &[("pair", pair), ("file", file)])
            }
            Self::Ready { pair } => {
                Key::BergamotModelReadyForPair.format(language, &[("pair", pair)])
            }
            Self::Downloading {
                pair,
                file,
                done,
                total,
            } => {
                let percent = total
                    .filter(|total| *total > 0)
                    .map(|total| format!(" ({}%)", done.saturating_mul(100) / total))
                    .unwrap_or_default();
                let file = if file == "preparing" {
                    Key::BergamotPreparing.text(language)
                } else {
                    file
                };
                Key::BergamotModelDownloading.format(
                    language,
                    &[("pair", pair), ("file", file), ("percent", &percent)],
                )
            }
            Self::Removing { pair } => {
                Key::BergamotModelRemoving.format(language, &[("pair", pair)])
            }
            Self::Error(error) => Key::BergamotModelError.format(language, &[("error", error)]),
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BergamotUi {
    state: BergamotUiState,
}

impl Default for BergamotUi {
    fn default() -> Self {
        Self {
            state: BergamotUiState::Unknown,
        }
    }
}

impl BergamotUi {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> &BergamotUiState {
        &self.state
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.state,
            BergamotUiState::Downloading { .. } | BergamotUiState::Removing { .. }
        )
    }

    /// Applies a status read from the model manager while no worker runs.
    pub fn refresh(&mut self, pair: &str, status: &PackageStatus) {
        if self.is_busy() {
            return;
        }
        self.state = match status {
            PackageStatus::Missing => BergamotUiState::Missing { pair: pair.into() },
            PackageStatus::Partial => BergamotUiState::Partial { pair: pair.into() },
            PackageStatus::Ready => BergamotUiState::Ready { pair: pair.into() },
            PackageStatus::Corrupt { file } => BergamotUiState::Corrupt {
                pair: pair.into(),
                file: file.clone(),
            },
        };
    }

    pub fn begin_download(&mut self, pair: &str) -> bool {
        if self.is_busy()
            || self.state.pair().is_some_and(|current| current != pair)
                && !matches!(
                    self.state,
                    BergamotUiState::Unknown | BergamotUiState::Error(_)
                )
        {
            return false;
        }
        self.state = BergamotUiState::Downloading {
            pair: pair.into(),
            file: "preparing".into(),
            done: 0,
            total: None,
        };
        true
    }

    pub fn progress(&mut self, pair: &str, file: String, done: u64, total: Option<u64>) {
        if let BergamotUiState::Downloading {
            pair: current_pair,
            file: current_file,
            done: current_done,
            total: current_total,
        } = &mut self.state
            && current_pair == pair
        {
            *current_pair = pair.to_owned();
            *current_file = file;
            *current_done = done;
            *current_total = total;
        }
    }

    pub fn download_finished(&mut self, pair: &str, result: &Result<(), BergamotModelError>) {
        if !matches!(self.state, BergamotUiState::Downloading { .. }) {
            return;
        }
        self.state = match result {
            Ok(()) => BergamotUiState::Ready { pair: pair.into() },
            Err(error) => BergamotUiState::Error(error.to_string()),
        };
    }

    pub fn begin_remove(&mut self, pair: &str) -> bool {
        if self.is_busy() {
            return false;
        }
        self.state = BergamotUiState::Removing { pair: pair.into() };
        true
    }

    pub fn remove_finished(&mut self, pair: &str, result: &Result<(), BergamotModelError>) {
        if !matches!(self.state, BergamotUiState::Removing { .. }) {
            return;
        }
        self.state = match result {
            Ok(()) => BergamotUiState::Missing { pair: pair.into() },
            Err(error) => BergamotUiState::Error(error.to_string()),
        };
    }

    /// Applies the catalog plan and per-package statuses while no worker runs.
    pub fn refresh_plan(&mut self, pair: &str, rows: &[BergamotPlanRow]) {
        if self.is_busy() {
            return;
        }
        if rows.is_empty() {
            self.state = BergamotUiState::Unavailable { pair: pair.into() };
            return;
        }
        if rows.iter().all(BergamotPlanRow::ready) {
            self.state = BergamotUiState::Ready { pair: pair.into() };
            return;
        }
        if let Some(row) = rows
            .iter()
            .find(|row| matches!(row.status, PackageStatus::Corrupt { .. }))
        {
            let file = match &row.status {
                PackageStatus::Corrupt { file } => file.clone(),
                _ => String::new(),
            };
            self.state = BergamotUiState::Corrupt {
                pair: row.pair.clone(),
                file,
            };
            return;
        }
        if rows.iter().any(|row| row.status != PackageStatus::Missing) {
            self.state = BergamotUiState::Partial { pair: pair.into() };
        } else {
            self.state = BergamotUiState::Missing { pair: pair.into() };
        }
    }

    pub fn set_error(&mut self, error: impl Into<String>) {
        self.state = BergamotUiState::Error(error.into());
    }
}

/// One package the catalog plan needs for a requested pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BergamotPlanRow {
    /// The leg's language pair (`ja-en`).
    pub pair: String,
    /// The catalogued package id.
    pub package: String,
    pub status: PackageStatus,
}

impl BergamotPlanRow {
    pub fn ready(&self) -> bool {
        self.status == PackageStatus::Ready
    }

    pub fn status_label(&self, language: Language) -> String {
        match &self.status {
            PackageStatus::Ready => Key::BergamotPackageReady.text(language).to_owned(),
            PackageStatus::Missing => Key::BergamotPackageMissing.text(language).to_owned(),
            PackageStatus::Partial => Key::BergamotPackagePartial.text(language).to_owned(),
            PackageStatus::Corrupt { file } => {
                Key::BergamotPackageCorrupt.format(language, &[("file", file)])
            }
        }
    }
}

/// The catalog plan rows for `pair`, in translation order.
pub fn plan_rows(models: &BergamotModels, pair: &str) -> Vec<BergamotPlanRow> {
    models
        .package_plan(pair)
        .packages()
        .into_iter()
        .map(|(leg, package)| BergamotPlanRow {
            pair: leg.to_owned(),
            package: package.to_owned(),
            status: models.status(leg),
        })
        .collect()
}

/// The prebuilt engine binary's installation state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineUiState {
    Unknown,
    /// No library is installed, but a catalogued artifact can be downloaded.
    Missing,
    /// No library is installed and the platform has no catalogued artifact.
    Manual,
    Installed {
        path: String,
    },
    Downloading {
        done: u64,
        total: Option<u64>,
    },
    Error(String),
}

impl EngineUiState {
    pub fn label(&self, language: Language) -> String {
        match self {
            Self::Unknown => Key::BergamotEngineUnknown.text(language).to_owned(),
            Self::Missing => Key::BergamotEngineMissing.text(language).to_owned(),
            Self::Manual => Key::BergamotEngineManual.text(language).to_owned(),
            Self::Installed { path } => {
                Key::BergamotEngineInstalledAt.format(language, &[("path", path)])
            }
            Self::Downloading { done, total } => {
                let percent = total
                    .filter(|total| *total > 0)
                    .map(|total| format!(" ({}%)", done.saturating_mul(100) / total))
                    .unwrap_or_default();
                Key::BergamotEngineDownloading.format(language, &[("percent", &percent)])
            }
            Self::Error(error) => Key::BergamotEngineError.format(language, &[("error", error)]),
        }
    }

    pub fn progress(&self) -> Option<f32> {
        match self {
            Self::Downloading {
                done,
                total: Some(total),
            } if *total > 0 => Some((*done as f32 / *total as f32).clamp(0.0, 1.0)),
            _ => None,
        }
    }
}

/// The prebuilt engine binary installation state machine for the settings panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineUi {
    state: EngineUiState,
}

impl Default for EngineUi {
    fn default() -> Self {
        Self {
            state: EngineUiState::Unknown,
        }
    }
}

impl EngineUi {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> &EngineUiState {
        &self.state
    }

    pub fn is_busy(&self) -> bool {
        matches!(self.state, EngineUiState::Downloading { .. })
    }

    /// Applies the resolved binary path and whether the platform has a
    /// catalogued artifact, while no download runs.
    pub fn refresh(&mut self, installed: Option<&Path>, downloadable: bool) {
        if self.is_busy() {
            return;
        }
        self.state = match installed {
            Some(path) => EngineUiState::Installed {
                path: path.display().to_string(),
            },
            None if downloadable => EngineUiState::Missing,
            None => EngineUiState::Manual,
        };
    }

    pub fn begin_download(&mut self) -> bool {
        if self.is_busy() {
            return false;
        }
        self.state = EngineUiState::Downloading {
            done: 0,
            total: None,
        };
        true
    }

    pub fn progress(&mut self, done: u64, total: Option<u64>) {
        if matches!(self.state, EngineUiState::Downloading { .. }) {
            self.state = EngineUiState::Downloading { done, total };
        }
    }

    pub fn download_finished(&mut self, result: &Result<PathBuf, BergamotModelError>) {
        if !self.is_busy() {
            return;
        }
        self.state = match result {
            Ok(path) => EngineUiState::Installed {
                path: path.display().to_string(),
            },
            Err(error) => EngineUiState::Error(error.to_string()),
        };
    }

    pub fn set_error(&mut self, error: impl Into<String>) {
        self.state = EngineUiState::Error(error.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_models(root: &std::path::Path, pairs: &[&str]) -> BergamotModels {
        let sha = "a".repeat(64);
        let mut text = String::from("version = 1\n");
        for pair in pairs {
            text.push_str(&format!(
                "[packages.{pair}]\nid = \"id-{pair}\"\n[[packages.{pair}.files]]\ndest = \"model.bin\"\nurl = \"https://example.test/{pair}.bin\"\nsha256 = \"{sha}\"\nsize = 1\n"
            ));
        }
        BergamotModels::new(
            root,
            overglot_bergamot::BergamotRegistry::from_toml_str(&text).unwrap(),
        )
    }

    fn row(pair: &str, status: PackageStatus) -> BergamotPlanRow {
        BergamotPlanRow {
            pair: pair.into(),
            package: format!("id-{pair}"),
            status,
        }
    }

    #[test]
    fn plan_rows_follow_the_catalog_plan() {
        let dir = tempfile::tempdir().unwrap();
        let models = test_models(dir.path(), &["ja-en", "en-ru"]);
        let rows = plan_rows(&models, "ja-ru");
        assert_eq!(
            rows.iter().map(|row| row.pair.as_str()).collect::<Vec<_>>(),
            ["ja-en", "en-ru"]
        );
        assert!(rows.iter().all(|row| row.status == PackageStatus::Missing));
        assert!(plan_rows(&models, "ja-de").is_empty());
    }

    #[test]
    fn refresh_plan_summarizes_the_packages() {
        let mut ui = BergamotUi::new();
        ui.refresh_plan(
            "ja-ru",
            &[
                row("ja-en", PackageStatus::Ready),
                row("en-ru", PackageStatus::Missing),
            ],
        );
        assert_eq!(
            ui.state(),
            &BergamotUiState::Partial {
                pair: "ja-ru".into()
            }
        );

        ui.refresh_plan(
            "ja-ru",
            &[
                row("ja-en", PackageStatus::Ready),
                row("en-ru", PackageStatus::Ready),
            ],
        );
        assert!(matches!(ui.state(), BergamotUiState::Ready { .. }));

        ui.refresh_plan(
            "ja-ru",
            &[
                row(
                    "ja-en",
                    PackageStatus::Corrupt {
                        file: "model.bin".into(),
                    },
                ),
                row("en-ru", PackageStatus::Ready),
            ],
        );
        assert_eq!(
            ui.state(),
            &BergamotUiState::Corrupt {
                pair: "ja-en".into(),
                file: "model.bin".into()
            }
        );

        ui.refresh_plan("ja-ru", &[]);
        assert_eq!(
            ui.state(),
            &BergamotUiState::Unavailable {
                pair: "ja-ru".into()
            }
        );
        assert!(
            ui.state()
                .label(Language::Russian)
                .contains("не опубликован")
        );
        assert!(
            ui.state()
                .label(Language::English)
                .contains("No model package")
        );
    }

    #[test]
    fn engine_ui_tracks_manual_download_and_install() {
        let mut ui = EngineUi::new();
        ui.refresh(None, false);
        assert_eq!(ui.state(), &EngineUiState::Manual);
        ui.refresh(None, true);
        assert_eq!(ui.state(), &EngineUiState::Missing);

        assert!(ui.begin_download());
        assert!(ui.is_busy());
        ui.progress(50, Some(100));
        assert_eq!(ui.state().progress(), Some(0.5));
        let path = std::path::PathBuf::from("/tmp/translateLocally");
        ui.download_finished(&Ok(path));
        assert!(matches!(ui.state(), EngineUiState::Installed { .. }));
        assert!(!ui.is_busy());

        ui.refresh(Some(std::path::Path::new("/x/translateLocally")), true);
        assert_eq!(
            ui.state(),
            &EngineUiState::Installed {
                path: "/x/translateLocally".into()
            }
        );

        let mut failing = EngineUi::new();
        failing.refresh(None, true);
        failing.begin_download();
        failing.download_finished(&Err(BergamotModelError::Offline));
        assert!(matches!(failing.state(), EngineUiState::Error(_)));
        assert!(!failing.is_busy());
    }

    #[test]
    fn statuses_map_to_labels_per_pair() {
        let mut ui = BergamotUi::new();
        ui.refresh("ja-ru", &PackageStatus::Missing);
        assert_eq!(
            ui.state(),
            &BergamotUiState::Missing {
                pair: "ja-ru".into()
            }
        );
        assert!(ui.state().label(Language::Russian).contains("ja-ru"));
        assert!(
            ui.state()
                .label(Language::Russian)
                .contains("не установлен")
        );
        assert!(
            ui.state()
                .label(Language::English)
                .contains("not installed")
        );

        ui.refresh("ja-ru", &PackageStatus::Ready);
        assert_eq!(
            ui.state(),
            &BergamotUiState::Ready {
                pair: "ja-ru".into()
            }
        );
    }

    #[test]
    fn download_reports_progress_and_finishes_ready() {
        let mut ui = BergamotUi::new();
        ui.refresh("ja-ru", &PackageStatus::Missing);
        assert!(ui.begin_download("ja-ru"));
        assert!(ui.is_busy());

        ui.progress("ja-ru", "model.bin".into(), 50, Some(100));
        assert_eq!(
            ui.state(),
            &BergamotUiState::Downloading {
                pair: "ja-ru".into(),
                file: "model.bin".into(),
                done: 50,
                total: Some(100)
            }
        );
        assert_eq!(ui.state().progress(), Some(0.5));

        ui.download_finished("ja-ru", &Ok(()));
        assert!(matches!(ui.state(), BergamotUiState::Ready { .. }));
        assert!(!ui.is_busy());
    }

    #[test]
    fn a_failed_download_shows_an_error_and_allows_retry() {
        let mut ui = BergamotUi::new();
        ui.refresh("ja-ru", &PackageStatus::Missing);
        ui.begin_download("ja-ru");
        ui.download_finished("ja-ru", &Err(BergamotModelError::Offline));
        assert!(matches!(ui.state(), BergamotUiState::Error(_)));
        assert!(ui.begin_download("ja-ru"));
    }

    #[test]
    fn remove_transitions_to_missing() {
        let mut ui = BergamotUi::new();
        ui.refresh("ja-ru", &PackageStatus::Ready);
        assert!(ui.begin_remove("ja-ru"));
        assert!(ui.is_busy(), "a removal in progress is busy");
        assert!(!ui.begin_remove("ja-ru"), "a second removal is refused");
        ui.remove_finished("ja-ru", &Ok(()));
        assert!(matches!(ui.state(), BergamotUiState::Missing { .. }));
        assert!(!ui.is_busy());
    }
}
