use std::sync::mpsc::Sender;

use crate::pipeline::state::PipelineState;
use ksni::blocking::Handle;
use ksni::menu::{MenuItem, StandardItem, SubMenu};
use overglot_settings::ProfileSummary;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayAction {
    OpenSettings,
    Pause,
    Resume,
    PickRegion,
    PositionOverlay,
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
    Error(String),
}

impl TrayStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Idle => "Idle".into(),
            Self::StartingCapture => "Starting capture".into(),
            Self::Capturing => "Capturing".into(),
            Self::Translating => "Translating".into(),
            Self::Showing => "Showing translation".into(),
            Self::Paused => "Paused".into(),
            Self::Error(message) => format!("Error: {message}"),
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
    profiles: Vec<ProfileSummary>,
    active_profile: String,
    actions: Sender<TrayAction>,
}

impl OverglotTray {
    pub fn new(actions: Sender<TrayAction>) -> Self {
        Self {
            status: TrayStatus::Idle,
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
        let description = if self.active_profile.is_empty() {
            self.status.label()
        } else {
            format!("Profile: {}\n{}", self.active_profile, self.status.label())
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
                label: format!("Status: {}", self.status.label()),
                enabled: false,
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
        ];
        if self.status.is_paused() {
            items.push(
                StandardItem {
                    label: "Resume".into(),
                    icon_name: "media-playback-start".into(),
                    activate: Box::new(|tray: &mut Self| tray.send(TrayAction::Resume)),
                    ..Default::default()
                }
                .into(),
            );
        } else {
            items.push(
                StandardItem {
                    label: "Pause".into(),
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
                    label: "Profiles".into(),
                    submenu,
                    ..Default::default()
                }
                .into(),
            );
        }
        items.push(
            StandardItem {
                label: "Select subtitle region…".into(),
                icon_name: "edit-select-all".into(),
                activate: Box::new(|tray: &mut Self| tray.send(TrayAction::PickRegion)),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            StandardItem {
                label: "Position overlay…".into(),
                icon_name: "transform-move".into(),
                activate: Box::new(|tray: &mut Self| tray.send(TrayAction::PositionOverlay)),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            StandardItem {
                label: "Settings…".into(),
                icon_name: "preferences-system".into(),
                activate: Box::new(|tray: &mut Self| tray.send(TrayAction::OpenSettings)),
                ..Default::default()
            }
            .into(),
        );
        items.push(MenuItem::Separator);
        items.push(
            StandardItem {
                label: "Quit".into(),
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

    use super::*;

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
        let (sender, receiver) = mpsc::channel();
        let mut tray = OverglotTray::new(sender);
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
        let (sender, _receiver) = mpsc::channel();
        let mut tray = OverglotTray::new(sender);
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
        let (sender, _receiver) = mpsc::channel();
        let mut tray = OverglotTray::new(sender);
        tray.status = TrayStatus::Error("capture lost".into());
        assert_eq!(tray.status(), ksni::Status::NeedsAttention);
        assert!(tray.title().contains("capture lost"));
    }

    #[test]
    fn idle_and_paused_items_stay_visible() {
        let (sender, _receiver) = mpsc::channel();
        let mut tray = OverglotTray::new(sender);
        assert_eq!(tray.status(), ksni::Status::Active);

        tray.status = TrayStatus::Paused;
        assert_eq!(tray.status(), ksni::Status::Active);
    }

    #[test]
    fn pause_and_resume_labels_follow_the_status() {
        let (sender, _receiver) = mpsc::channel();
        let mut tray = OverglotTray::new(sender);
        let labels = menu_labels(&tray);
        assert!(labels.iter().any(|label| label == "Pause"));
        assert!(!labels.iter().any(|label| label == "Resume"));

        tray.status = TrayStatus::Paused;
        let labels = menu_labels(&tray);
        assert!(labels.iter().any(|label| label == "Resume"));
        assert!(!labels.iter().any(|label| label == "Pause"));
        assert!(labels.iter().any(|label| label == "Quit"));
    }

    #[test]
    fn menu_actions_reach_the_runtime_channel() {
        let (sender, receiver) = mpsc::channel();
        let mut tray = OverglotTray::new(sender);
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
        let (sender, receiver) = mpsc::channel();
        let mut tray = OverglotTray::new(sender);
        tray.activate(0, 0);
        assert_eq!(receiver.try_recv(), Ok(TrayAction::OpenSettings));
    }

    #[test]
    fn select_region_action_reaches_the_runtime_channel() {
        let (sender, receiver) = mpsc::channel();
        let mut tray = OverglotTray::new(sender);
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
        let (sender, receiver) = mpsc::channel();
        let mut tray = OverglotTray::new(sender);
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
