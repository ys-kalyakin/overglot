use std::sync::mpsc::Sender;

use crate::pipeline::state::PipelineState;
use ksni::blocking::Handle;
use ksni::menu::{MenuItem, StandardItem};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    OpenSettings,
    Pause,
    Resume,
    PickRegion,
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayStatus {
    Idle,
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
    actions: Sender<TrayAction>,
}

impl OverglotTray {
    pub fn new(actions: Sender<TrayAction>) -> Self {
        Self {
            status: TrayStatus::Idle,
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
        format!("overglot — {}", self.status.label())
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
        ksni::ToolTip {
            title: "overglot".into(),
            description: self.status.label(),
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
}
