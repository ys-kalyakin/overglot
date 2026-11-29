use std::sync::mpsc::Sender;

use crate::pipeline::state::PipelineState;
use ksni::blocking::Handle;
use ksni::menu::{MenuItem, StandardItem, SubMenu};
use overglot_i18n::{Key, Language};
use overglot_settings::ProfileSummary;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayAction {
    OpenSettings,
    Pause,
    Resume,
    PickRegion,
    PositionOverlay,
    ShowHistory,
    SelectProfile(String),
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayStatus {
    Idle,
    StartingCapture,
    Capturing,
    Translating,
    Showing,
    Paused,
    /// The settings window could not reach a running instance.
    RuntimeUnavailable,
    Error(String),
    /// A status payload this build does not recognize. The raw value is shown
    /// verbatim so a mixed-version control connection is visible, not blank.
    Unknown(String),
}

impl TrayStatus {
    /// Stable, language-independent control-socket code.
    pub fn code(&self) -> String {
        match self {
            Self::Idle => "idle".into(),
            Self::StartingCapture => "starting-capture".into(),
            Self::Capturing => "capturing".into(),
            Self::Translating => "translating".into(),
            Self::Showing => "showing".into(),
            Self::Paused => "paused".into(),
            Self::RuntimeUnavailable => "runtime-unavailable".into(),
            Self::Error(message) => {
                format!("error:{}", message.replace(['\r', '\n'], " "))
            }
            Self::Unknown(raw) => raw.clone(),
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "idle" => Self::Idle,
            "starting-capture" => Self::StartingCapture,
            "capturing" => Self::Capturing,
            "translating" => Self::Translating,
            "showing" => Self::Showing,
            "paused" => Self::Paused,
            "runtime-unavailable" => Self::RuntimeUnavailable,
            _ => match code.strip_prefix("error:") {
                Some(message) => Self::Error(message.to_owned()),
                None => Self::Unknown(code.to_owned()),
            },
        }
    }

    pub fn label(&self, language: Language) -> String {
        match self {
            Self::Idle => Key::StatusIdle.text(language).to_owned(),
            Self::StartingCapture => Key::StatusStartingCapture.text(language).to_owned(),
            Self::Capturing => Key::StatusCapturing.text(language).to_owned(),
            Self::Translating => Key::StatusTranslating.text(language).to_owned(),
            Self::Showing => Key::StatusShowing.text(language).to_owned(),
            Self::Paused => Key::StatusPaused.text(language).to_owned(),
            Self::RuntimeUnavailable => Key::RuntimeNotRunning.text(language).to_owned(),
            Self::Error(message) => Key::StatusError.format(language, &[("detail", message)]),
            Self::Unknown(raw) => raw.clone(),
        }
    }

    pub fn is_paused(&self) -> bool {
        matches!(self, Self::Paused)
    }

    pub fn is_error(&self) -> bool {
        matches!(self, Self::Error(_))
    }
}

impl From<&PipelineState> for TrayStatus {
    fn from(state: &PipelineState) -> Self {
        match state {
            PipelineState::Idle => Self::Idle,
            PipelineState::Watching | PipelineState::Settling => Self::Capturing,
            PipelineState::Translating => Self::Translating,
            PipelineState::Showing => Self::Showing,
            PipelineState::Paused => Self::Paused,
            PipelineState::Error { message, .. } => Self::Error(message.clone()),
        }
    }
}

/// StatusNotifierItem tray. Actions are sent to the runtime through a channel
/// so menu callbacks never block the D-Bus thread.
pub struct OverglotTray {
    status: TrayStatus,
    language: Language,
    profiles: Vec<ProfileSummary>,
    active_profile: String,
    actions: Sender<TrayAction>,
}

impl OverglotTray {
    pub fn new(actions: Sender<TrayAction>) -> Self {
        Self {
            status: TrayStatus::Idle,
            language: Language::Russian,
            profiles: Vec::new(),
            active_profile: String::new(),
            actions,
        }
    }

    fn send(&self, action: TrayAction) {
        let _ = self.actions.send(action);
    }
}

impl ksni::Tray for OverglotTray {
    fn id(&self) -> String {
        "overglot".into()
    }

    fn title(&self) -> String {
        let base = if self.active_profile.is_empty() {
            "overglot".to_owned()
        } else {
            format!("overglot — {}", self.active_profile)
        };
        match &self.status {
            TrayStatus::Error(message) => format!("{base} — {message}"),
            _ => base,
        }
    }

    fn icon_name(&self) -> String {
        "accessories-dictionary".into()
    }

    fn status(&self) -> ksni::Status {
        // Plasma hides passive StatusNotifierItems from the tray. The app is a
        // long-running tray application, so Idle and Paused must stay Active;
        // otherwise pausing makes the icon (and the Resume action) disappear.
        if self.status.is_error() {
            ksni::Status::NeedsAttention
        } else {
            ksni::Status::Active
        }
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let status = self.status.label(self.language);
        let description = if self.active_profile.is_empty() {
            status
        } else {
            Key::TrayProfile.format(
                self.language,
                &[("profile", &self.active_profile), ("status", &status)],
            )
        };
        ksni::ToolTip {
            title: "overglot".into(),
            description,
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(TrayAction::OpenSettings);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let mut items = vec![
            StandardItem {
                label: Key::TrayStatus.format(
                    self.language,
                    &[("status", &self.status.label(self.language))],
                ),
                enabled: false,
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
        ];
        if self.status.is_paused() {
            items.push(
                StandardItem {
                    label: Key::CommonResume.text(self.language).into(),
                    icon_name: "media-playback-start".into(),
                    activate: Box::new(|tray: &mut Self| tray.send(TrayAction::Resume)),
                    ..Default::default()
                }
                .into(),
            );
        } else {
            items.push(
                StandardItem {
                    label: Key::CommonPause.text(self.language).into(),
                    icon_name: "media-playback-pause".into(),
                    activate: Box::new(|tray: &mut Self| tray.send(TrayAction::Pause)),
                    ..Default::default()
                }
                .into(),
            );
        }
        if !self.profiles.is_empty() {
            let submenu = self
                .profiles
                .iter()
                .map(|profile| {
                    let label = if profile.active {
                        format!("✓ {}", profile.name)
                    } else {
                        profile.name.clone()
                    };
                    let slug = profile.slug.clone();
                    StandardItem {
                        label,
                        icon_name: "user-identity".into(),
                        activate: Box::new(move |tray: &mut Self| {
                            tray.send(TrayAction::SelectProfile(slug.clone()))
                        }),
                        ..Default::default()
                    }
                    .into()
                })
                .collect();
            items.push(
                SubMenu {
                    label: Key::TrayProfiles.text(self.language).into(),
                    submenu,
                    ..Default::default()
                }
                .into(),
            );
        }
        items.push(
            StandardItem {
                label: Key::TraySelectRegion.text(self.language).into(),
                icon_name: "edit-select-all".into(),
                activate: Box::new(|tray: &mut Self| tray.send(TrayAction::PickRegion)),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            StandardItem {
                label: Key::TrayPositionOverlay.text(self.language).into(),
                icon_name: "transform-move".into(),
                activate: Box::new(|tray: &mut Self| tray.send(TrayAction::PositionOverlay)),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            StandardItem {
                label: Key::TrayHistory.text(self.language).into(),
                icon_name: "document-open-recent".into(),
                activate: Box::new(|tray: &mut Self| tray.send(TrayAction::ShowHistory)),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            StandardItem {
                label: Key::TraySettings.text(self.language).into(),
                icon_name: "preferences-system".into(),
                activate: Box::new(|tray: &mut Self| tray.send(TrayAction::OpenSettings)),
                ..Default::default()
            }
            .into(),
        );
        items.push(MenuItem::Separator);
        items.push(
            StandardItem {
                label: Key::TrayQuit.text(self.language).into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|tray: &mut Self| tray.send(TrayAction::Quit)),
                ..Default::default()
            }
            .into(),
        );
        items
    }
}

pub struct TrayHandle {
    handle: Handle<OverglotTray>,
}

impl TrayHandle {
    /// Spawns the tray. A missing StatusNotifierItem host is an error the
    /// caller may log and continue without a tray.
    pub fn spawn(actions: Sender<TrayAction>) -> Result<Self, ksni::Error> {
        let tray = OverglotTray::new(actions);
        let handle = ksni::blocking::TrayMethods::spawn(tray)?;
        Ok(Self { handle })
    }

    pub fn set_status(&self, status: TrayStatus) {
        let _ = self.handle.update(|tray| tray.status = status);
    }

    pub fn set_language(&self, language: Language) {
        let _ = self.handle.update(|tray| tray.language = language);
    }

    pub fn set_profiles(&self, profiles: Vec<ProfileSummary>, active_profile: String) {
        let _ = self.handle.update(|tray| {
            tray.profiles = profiles;
            tray.active_profile = active_profile;
        });
    }

    pub fn shutdown(&self) {
        self.handle.shutdown().wait();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use ksni::Tray;
    use overglot_core::Stage;
    use overglot_i18n::Language;

    use super::*;

    fn english_tray() -> (OverglotTray, mpsc::Receiver<TrayAction>) {
        let (sender, receiver) = mpsc::channel();
        let mut tray = OverglotTray::new(sender);
        tray.language = Language::English;
        (tray, receiver)
    }

    fn menu_labels(tray: &OverglotTray) -> Vec<String> {
        tray.menu()
            .into_iter()
            .filter_map(|item| match item {
                MenuItem::Standard(item) => Some(item.label),
                _ => None,
            })
            .collect()
    }

    fn profile_labels(tray: &OverglotTray) -> Vec<String> {
        tray.menu()
            .into_iter()
            .find_map(|item| match item {
                MenuItem::SubMenu(submenu) if submenu.label == "Profiles" => Some(
                    submenu
                        .submenu
                        .into_iter()
                        .filter_map(|item| match item {
                            MenuItem::Standard(item) => Some(item.label),
                            _ => None,
                        })
                        .collect(),
                ),
                _ => None,
            })
            .unwrap_or_default()
    }

    #[test]
    fn profiles_are_listed_in_a_submenu_with_the_active_one_marked() {
        let (mut tray, receiver) = english_tray();
        tray.profiles = vec![
            ProfileSummary {
                slug: "default".into(),
                name: "Default".into(),
                active: false,
                setup_complete: true,
                valid: true,
                error: None,
            },
            ProfileSummary {
                slug: "elden-ring".into(),
                name: "Elden Ring".into(),
                active: true,
                setup_complete: true,
                valid: true,
                error: None,
            },
        ];
        tray.active_profile = "Elden Ring".into();
        assert_eq!(
            profile_labels(&tray),
            vec!["Default".to_owned(), "✓ Elden Ring".to_owned()]
        );
        let submenu = tray
            .menu()
            .into_iter()
            .find_map(|item| match item {
                MenuItem::SubMenu(submenu) if submenu.label == "Profiles" => Some(submenu),
                _ => None,
            })
            .expect("profiles submenu");
        if let MenuItem::Standard(item) = &submenu.submenu[1] {
            (item.activate)(&mut tray);
        }
        assert_eq!(
            receiver.try_recv().unwrap(),
            TrayAction::SelectProfile("elden-ring".into())
        );
    }

    #[test]
    fn pipeline_states_map_to_tray_status() {
        assert_eq!(
            TrayStatus::from(&PipelineState::Watching),
            TrayStatus::Capturing
        );
        assert_eq!(
            TrayStatus::from(&PipelineState::Translating),
            TrayStatus::Translating
        );
        assert_eq!(
            TrayStatus::from(&PipelineState::Showing),
            TrayStatus::Showing
        );
        assert_eq!(TrayStatus::from(&PipelineState::Paused), TrayStatus::Paused);
        assert_eq!(
            TrayStatus::from(&PipelineState::Error {
                stage: Stage::Ocr,
                message: "boom".into()
            }),
            TrayStatus::Error("boom".into())
        );
    }

    #[test]
    fn transient_pipeline_states_do_not_change_the_title() {
        let (mut tray, _receiver) = english_tray();
        tray.active_profile = "Persona 5 Royal".into();
        for status in [
            TrayStatus::Capturing,
            TrayStatus::Translating,
            TrayStatus::Showing,
        ] {
            tray.status = status;
            assert_eq!(tray.title(), "overglot — Persona 5 Royal");
        }
        tray.status = TrayStatus::Paused;
        assert_eq!(tray.title(), "overglot — Persona 5 Royal");
        tray.status = TrayStatus::Error("boom".into());
        assert!(tray.title().contains("boom"));
    }

    #[test]
    fn error_status_requests_attention() {
        let (mut tray, _receiver) = english_tray();
        tray.status = TrayStatus::Error("capture lost".into());
        assert_eq!(tray.status(), ksni::Status::NeedsAttention);
        assert!(tray.title().contains("capture lost"));
    }

    #[test]
    fn idle_and_paused_items_stay_visible() {
        let (mut tray, _receiver) = english_tray();
        assert_eq!(tray.status(), ksni::Status::Active);

        tray.status = TrayStatus::Paused;
        assert_eq!(tray.status(), ksni::Status::Active);
    }

    #[test]
    fn the_history_action_is_present_and_localized() {
        let (mut tray, receiver) = english_tray();
        let item = tray
            .menu()
            .into_iter()
            .find_map(|item| match item {
                MenuItem::Standard(item) if item.label == "Translation history…" => Some(item),
                _ => None,
            })
            .expect("history item");

        (item.activate)(&mut tray);
        assert_eq!(receiver.try_recv(), Ok(TrayAction::ShowHistory));

        tray.language = Language::Russian;
        assert!(
            menu_labels(&tray)
                .iter()
                .any(|label| label == "История перевода…")
        );
    }

    #[test]
    fn pause_and_resume_labels_follow_the_status_and_language() {
        let (mut tray, _receiver) = english_tray();
        let labels = menu_labels(&tray);
        assert!(labels.iter().any(|label| label == "Pause"));
        assert!(!labels.iter().any(|label| label == "Resume"));

        tray.status = TrayStatus::Paused;
        let labels = menu_labels(&tray);
        assert!(labels.iter().any(|label| label == "Resume"));
        assert!(!labels.iter().any(|label| label == "Pause"));
        assert!(labels.iter().any(|label| label == "Quit"));

        tray.language = Language::Russian;
        let labels = menu_labels(&tray);
        assert!(
            labels.iter().any(|label| label == "Продолжить"),
            "{labels:?}"
        );
        assert!(labels.iter().any(|label| label == "Выход"), "{labels:?}");
        assert!(!labels.iter().any(|label| label == "Pause"), "{labels:?}");
    }

    #[test]
    fn status_codes_round_trip_and_unknown_codes_stay_raw() {
        for status in [
            TrayStatus::Idle,
            TrayStatus::StartingCapture,
            TrayStatus::Capturing,
            TrayStatus::Translating,
            TrayStatus::Showing,
            TrayStatus::Paused,
            TrayStatus::RuntimeUnavailable,
            TrayStatus::Error("capture lost".into()),
        ] {
            assert_eq!(TrayStatus::from_code(&status.code()), status);
        }
        assert_eq!(
            TrayStatus::from_code("Idle"),
            TrayStatus::Unknown("Idle".into())
        );
        assert_eq!(
            TrayStatus::Unknown("Idle".into()).label(Language::English),
            "Idle"
        );
    }

    #[test]
    fn status_labels_are_localized() {
        assert_eq!(TrayStatus::Idle.label(Language::Russian), "Ожидание");
        assert_eq!(TrayStatus::Idle.label(Language::English), "Idle");
        assert_eq!(
            TrayStatus::Error("boom".into()).label(Language::Russian),
            "Ошибка: boom"
        );
        assert_eq!(
            TrayStatus::Error("boom".into()).label(Language::English),
            "Error: boom"
        );
    }

    #[test]
    fn error_codes_are_single_line_for_the_control_socket() {
        assert_eq!(
            TrayStatus::Error("line one\nline two".into()).code(),
            "error:line one line two"
        );
    }

    #[test]
    fn menu_actions_reach_the_runtime_channel() {
        let (mut tray, receiver) = english_tray();
        let item = tray
            .menu()
            .into_iter()
            .find_map(|item| match item {
                MenuItem::Standard(item) if item.label == "Quit" => Some(item),
                _ => None,
            })
            .expect("quit item");
        (item.activate)(&mut tray);
        assert_eq!(receiver.try_recv(), Ok(TrayAction::Quit));
    }

    #[test]
    fn activate_opens_settings() {
        let (mut tray, receiver) = english_tray();
        tray.activate(0, 0);
        assert_eq!(receiver.try_recv(), Ok(TrayAction::OpenSettings));
    }

    #[test]
    fn select_region_action_reaches_the_runtime_channel() {
        let (mut tray, receiver) = english_tray();
        let item = tray
            .menu()
            .into_iter()
            .find_map(|item| match item {
                MenuItem::Standard(item) if item.label == "Select subtitle region…" => Some(item),
                _ => None,
            })
            .expect("select-region item");
        (item.activate)(&mut tray);
        assert_eq!(receiver.try_recv(), Ok(TrayAction::PickRegion));
    }

    #[test]
    fn position_overlay_action_reaches_the_runtime_channel() {
        let (mut tray, receiver) = english_tray();
        let item = tray
            .menu()
            .into_iter()
            .find_map(|item| match item {
                MenuItem::Standard(item) if item.label == "Position overlay…" => Some(item),
                _ => None,
            })
            .expect("position-overlay item");
        (item.activate)(&mut tray);
        assert_eq!(receiver.try_recv(), Ok(TrayAction::PositionOverlay));
    }
}
