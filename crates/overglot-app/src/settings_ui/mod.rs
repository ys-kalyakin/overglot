use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke,
    Vec2,
};
use overglot_bergamot::{
    BergamotModelError, BergamotModels, EngineCatalog, HttpDownloader as BergamotDownloader,
    current_platform, engine_dir, install_engine, resolve_engine,
};
use overglot_core::{EngineKind, OutputInfo, OverlayPosition};
use overglot_i18n::{Key, Language, UiLanguage, resolve};
use overglot_ocr::models::{HttpDownloader, ModelError, ModelManager, ModelManifest};
use overglot_overlay::{
    output::query_outputs,
    picker::{PickerOutcome, PickerSession},
    positioner::{PositionOutcome, PositionSession},
};
use overglot_settings::{
    CAPTURE_IO_TIMEOUT, CaptureReply, ControlClient, ControlCommand, ControlError, ControlReply,
    SettingsController, SettingsDraft, SetupFacts, SetupItem,
};

use crate::{
    bergamot_ui::{BergamotUi, EngineUi, plan_rows},
    kwin::KwinCaptureExclusion,
    models::ModelUi,
    overlay_positioner::sample_panel,
    region_picker::{PickerUiState, SharedPickerUiState, picker_request, resolve_picker_output},
    tray::TrayStatus,
};

mod overlay;
mod pages;
mod presets;
mod preview;
mod theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiCommand {
    SettingsChanged,
    RequestCapture,
    Pause,
    Resume,
    PickRegion,
    PositionOverlay,
    Quit,
}

/// Sends settings-window intents to the running runtime over its control
/// socket. The settings window is a separate process so closing it never
/// stops capture, translation, the overlay, or the tray.
pub struct CommandSink {
    socket: PathBuf,
}

impl CommandSink {
    pub fn new(socket: impl Into<PathBuf>) -> Self {
        Self {
            socket: socket.into(),
        }
    }

    fn send(&self, command: UiCommand) -> Result<ControlReply, ControlError> {
        ControlClient::send(&self.socket, control_command(command))
    }

    fn send_capture_async(&self) -> Receiver<Result<ControlReply, ControlError>> {
        let socket = self.socket.clone();
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let result = ControlClient::send_with_timeout(
                &socket,
                ControlCommand::Capture,
                CAPTURE_IO_TIMEOUT,
            );
            let _ = sender.send(result);
        });
        receiver
    }

    fn send_position_async(&self) -> Receiver<Result<ControlReply, ControlError>> {
        let socket = self.socket.clone();
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let result = ControlClient::send_with_timeout(
                &socket,
                ControlCommand::PositionOverlay,
                CAPTURE_IO_TIMEOUT,
            );
            let _ = sender.send(result);
        });
        receiver
    }
}

fn capture_feedback(language: Language, reply: &CaptureReply) -> String {
    match reply {
        CaptureReply::Started => Key::CaptureStarted.text(language).to_owned(),
        CaptureReply::StartedWithToken => Key::CaptureRestoring.text(language).to_owned(),
        CaptureReply::AlreadyActive => Key::CaptureAlreadyActive.text(language).to_owned(),
        CaptureReply::Error(error) => Key::CaptureStartFailed.format(language, &[("error", error)]),
    }
}

fn monitor_change_needs_renewal(previous: Option<&str>, next: Option<&str>) -> bool {
    matches!(
        (previous, next),
        (Some(previous), Some(next)) if previous != next
    )
}

fn grant_state(token_present: bool, runtime_status: &str) -> bool {
    token_present
        || matches!(
            TrayStatus::from_code(runtime_status),
            TrayStatus::Capturing | TrayStatus::Translating | TrayStatus::Showing
        )
}

fn needs_grant_renewal(granted: bool, runtime_status: &str) -> bool {
    !granted
        && matches!(
            TrayStatus::from_code(runtime_status),
            TrayStatus::Error(detail) if detail.to_ascii_lowercase().contains("grant capture again")
        )
}

fn capture_permission_state(
    language: Language,
    granted: bool,
    renewal: bool,
) -> (&'static str, &'static str) {
    if granted {
        (
            Key::CapturePermissionGranted.text(language),
            Key::CapturePermissionGrantedHelp.text(language),
        )
    } else if renewal {
        (
            Key::CapturePermissionRenewal.text(language),
            Key::CapturePermissionRenewalHelp.text(language),
        )
    } else {
        (
            Key::CapturePermissionMissing.text(language),
            Key::CapturePermissionMissingHelp.text(language),
        )
    }
}

/// The persistent UI badge. Active capture/translation phases are deliberately
/// omitted: the pipeline cycles through them every few seconds, and showing
/// every transient phase makes the toolbar and Overview flicker.
#[allow(dead_code)]
fn runtime_badge(
    language: Language,
    paused: bool,
    runtime_status: &str,
) -> Option<(String, Color32)> {
    let status = TrayStatus::from_code(runtime_status.trim());
    if let TrayStatus::Error(detail) = &status {
        return Some((
            Key::StatusError.format(language, &[("detail", detail)]),
            theme::ERROR,
        ));
    }
    if paused {
        return Some((Key::StatusPaused.text(language).to_owned(), theme::WARNING));
    }
    match status {
        TrayStatus::Idle => Some((Key::StatusIdle.text(language).to_owned(), theme::MUTED)),
        TrayStatus::StartingCapture => Some((
            Key::StatusStartingCapture.text(language).to_owned(),
            theme::WARNING,
        )),
        TrayStatus::RuntimeUnavailable => Some((
            Key::RuntimeNotRunning.text(language).to_owned(),
            theme::MUTED,
        )),
        TrayStatus::Unknown(raw) if !raw.is_empty() => Some((raw, theme::MUTED)),
        _ => None,
    }
}

/// Short runtime label for the toolbar, where the full hero headline would be
/// repetitive.
pub(crate) fn runtime_compact(
    language: Language,
    paused: bool,
    runtime_status: &str,
) -> (String, Color32) {
    let status = TrayStatus::from_code(runtime_status.trim());
    if paused || status.is_paused() {
        return (Key::StatusPaused.text(language).to_owned(), theme::WARNING);
    }
    match status {
        TrayStatus::Idle => (Key::StatusReady.text(language).to_owned(), theme::SUCCESS),
        TrayStatus::StartingCapture => (
            Key::StatusStarting.text(language).to_owned(),
            theme::WARNING,
        ),
        TrayStatus::Capturing | TrayStatus::Translating | TrayStatus::Showing => {
            (Key::StatusRunning.text(language).to_owned(), theme::SUCCESS)
        }
        TrayStatus::Error(_) => (Key::CommonError.text(language).to_owned(), theme::ERROR),
        TrayStatus::RuntimeUnavailable => (
            Key::RuntimeNotRunning.text(language).to_owned(),
            theme::MUTED,
        ),
        TrayStatus::Unknown(raw) if !raw.trim().is_empty() => (raw, theme::MUTED),
        TrayStatus::Unknown(_) | TrayStatus::Paused => {
            (Key::CommonUnknown.text(language).to_owned(), theme::MUTED)
        }
    }
}

/// A stable, page-level view of the runtime state used by the toolbar and the
/// Overview hero. Unlike [`runtime_badge`], active capture/translation phases
/// share one "working" headline so the UI does not flicker between them.
pub(crate) fn runtime_headline(
    language: Language,
    paused: bool,
    runtime_status: &str,
) -> (String, String, Color32) {
    let status = TrayStatus::from_code(runtime_status.trim());
    if paused || status.is_paused() {
        return (
            Key::OverviewStatusHeroPaused.text(language).to_owned(),
            Key::StatusPausedDetail.text(language).to_owned(),
            theme::WARNING,
        );
    }
    match status {
        TrayStatus::Idle => (
            Key::OverviewStatusHeroReady.text(language).to_owned(),
            Key::StatusReadyDetail.text(language).to_owned(),
            theme::SUCCESS,
        ),
        TrayStatus::StartingCapture => (
            Key::OverviewStatusHeroStarting.text(language).to_owned(),
            Key::StatusStartingDetail.text(language).to_owned(),
            theme::WARNING,
        ),
        TrayStatus::Capturing | TrayStatus::Translating | TrayStatus::Showing => (
            Key::OverviewStatusHeroRunning.text(language).to_owned(),
            Key::StatusRunningDetail.text(language).to_owned(),
            theme::SUCCESS,
        ),
        TrayStatus::Error(detail) => (
            Key::OverviewStatusHeroError.text(language).to_owned(),
            detail,
            theme::ERROR,
        ),
        TrayStatus::RuntimeUnavailable => (
            Key::OverviewStatusHeroUnavailable.text(language).to_owned(),
            Key::StatusUnavailableDetail.text(language).to_owned(),
            theme::MUTED,
        ),
        TrayStatus::Paused => (
            Key::OverviewStatusHeroPaused.text(language).to_owned(),
            Key::StatusPausedDetail.text(language).to_owned(),
            theme::WARNING,
        ),
        TrayStatus::Unknown(raw) if !raw.trim().is_empty() => (raw, String::new(), theme::MUTED),
        TrayStatus::Unknown(_) => (
            Key::CommonUnknown.text(language).to_owned(),
            String::new(),
            theme::MUTED,
        ),
    }
}

fn feedback_color(text: &str) -> Color32 {
    let lower = text.to_lowercase();
    let error = [
        "не удалось",
        "ошибка",
        "failed",
        "error",
        "could not",
        "unavailable",
        "недоступ",
    ]
    .iter()
    .any(|needle| lower.contains(needle));
    if error {
        return theme::ERROR;
    }
    let success = [
        "сохран",
        "готов",
        "saved",
        "ready",
        "установлен",
        "confirmed",
    ]
    .iter()
    .any(|needle| lower.contains(needle));
    if success {
        theme::SUCCESS
    } else {
        theme::ACCENT
    }
}

fn control_command(command: UiCommand) -> ControlCommand {
    match command {
        UiCommand::SettingsChanged => ControlCommand::SettingsChanged,
        UiCommand::RequestCapture => ControlCommand::Capture,
        UiCommand::Pause => ControlCommand::Pause,
        UiCommand::Resume => ControlCommand::Resume,
        UiCommand::PickRegion => ControlCommand::PickRegion,
        UiCommand::PositionOverlay => ControlCommand::PositionOverlay,
        UiCommand::Quit => ControlCommand::Quit,
    }
}

enum ModelEvent {
    Progress {
        file: String,
        done: u64,
        total: Option<u64>,
    },
    Finished(Result<(), ModelError>),
}

enum BergamotModelEvent {
    Progress {
        pair: String,
        file: String,
        done: u64,
        total: Option<u64>,
    },
    Finished {
        pair: String,
        result: Result<(), BergamotModelError>,
    },
}

enum EngineEvent {
    Progress { done: u64, total: Option<u64> },
    Finished(Result<PathBuf, BergamotModelError>),
}

/// Shared handles the settings window observes and uses to steer the runtime.
pub struct SettingsHandles {
    pub picker: SharedPickerUiState,
    pub commands: CommandSink,
    pub capture_granted: Arc<AtomicBool>,
    pub paused: Arc<AtomicBool>,
    pub controls_enabled: bool,
    pub runtime_picker: bool,
    pub runtime_status: Arc<Mutex<String>>,
    /// Set once eframe creates the context. Background pollers wake the UI
    /// only when they publish a change.
    pub repaint: Arc<Mutex<Option<egui::Context>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsPage {
    Overview,
    Profiles,
    Overlay,
    Translation,
    Capture,
    Advanced,
    Setup,
}

impl SettingsPage {
    pub(crate) fn label(self, language: Language) -> &'static str {
        match self {
            Self::Overview => Key::NavOverview.text(language),
            Self::Profiles => Key::NavProfiles.text(language),
            Self::Overlay => Key::NavOverlay.text(language),
            Self::Translation => Key::NavTranslation.text(language),
            Self::Capture => Key::NavCapture.text(language),
            Self::Advanced => Key::NavAdvanced.text(language),
            Self::Setup => Key::NavSetup.text(language),
        }
    }

    pub(crate) fn subtitle(self, language: Language) -> &'static str {
        match self {
            Self::Overview => Key::SubtitleOverview.text(language),
            Self::Profiles => Key::SubtitleProfiles.text(language),
            Self::Overlay => Key::SubtitleOverlay.text(language),
            Self::Translation => Key::SubtitleTranslation.text(language),
            Self::Capture => Key::SubtitleCapture.text(language),
            Self::Advanced => Key::SubtitleAdvanced.text(language),
            Self::Setup => Key::SubtitleSetup.text(language),
        }
    }

    pub(crate) fn icon(self) -> theme::Icon {
        match self {
            Self::Overview => theme::Icon::Overview,
            Self::Profiles => theme::Icon::Profiles,
            Self::Overlay => theme::Icon::Overlay,
            Self::Translation => theme::Icon::Translation,
            Self::Capture => theme::Icon::Capture,
            Self::Advanced => theme::Icon::Advanced,
            Self::Setup => theme::Icon::Setup,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NavGroup {
    Workspace,
    Configuration,
    System,
}

impl NavGroup {
    pub(crate) const ALL: [Self; 3] = [Self::Workspace, Self::Configuration, Self::System];

    pub(crate) fn label(self, language: Language) -> &'static str {
        match self {
            Self::Workspace => Key::NavGroupWorkspace.text(language),
            Self::Configuration => Key::NavGroupConfiguration.text(language),
            Self::System => Key::NavGroupSystem.text(language),
        }
    }

    pub(crate) fn pages(self) -> &'static [SettingsPage] {
        match self {
            Self::Workspace => &[SettingsPage::Overview, SettingsPage::Profiles],
            Self::Configuration => &[
                SettingsPage::Translation,
                SettingsPage::Capture,
                SettingsPage::Overlay,
            ],
            Self::System => &[SettingsPage::Advanced],
        }
    }
}

#[allow(dead_code)]
pub(crate) fn available_pages(setup_incomplete: bool) -> Vec<SettingsPage> {
    let mut pages = Vec::with_capacity(7);
    if setup_incomplete {
        pages.push(SettingsPage::Setup);
    }
    pages.extend([
        SettingsPage::Overview,
        SettingsPage::Profiles,
        SettingsPage::Overlay,
        SettingsPage::Translation,
        SettingsPage::Capture,
        SettingsPage::Advanced,
    ]);
    pages
}

pub(crate) fn initial_page(setup_incomplete: bool) -> SettingsPage {
    if setup_incomplete {
        SettingsPage::Setup
    } else {
        SettingsPage::Overview
    }
}

pub(crate) fn filter_patterns_text(patterns: &[String]) -> String {
    patterns.join("\n")
}

pub(crate) fn parse_filter_patterns(input: &str) -> Vec<String> {
    input
        .lines()
        .map(str::trim)
        .filter(|pattern| !pattern.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(crate) fn page_for_field(field: &str) -> Option<SettingsPage> {
    if field.starts_with("profile.") || field == "dialogue.static_content_idle" {
        return Some(SettingsPage::Profiles);
    }
    if field == "overlay.style"
        || field.starts_with("overlay.style.")
        || field == "dialogue.advance_mode"
        || field == "dialogue.text_reveal"
        || field == "dialogue.min_visible_ms"
    {
        Some(SettingsPage::Overlay)
    } else if field == "general.source_language"
        || field == "target_language"
        || field == "general.game_notes"
        || field == "translation.openai.preset"
        || field == "translation.openai.base_url"
        || field == "translation.openai.model"
        || field == "translation.openai.api_key"
        || field == "translation.openai.api_key_required"
        || field == "translation.openai.stream"
        || field == "translation.openai.extra_body"
        || field == "translation.openai.context_lines"
        || field == "translation.openai.min_context_chars"
    {
        Some(SettingsPage::Translation)
    } else if field.starts_with("capture.") || field == "region" {
        Some(SettingsPage::Capture)
    } else if field == "translation.engines"
        || field.starts_with("translation.ollama.")
        || field.starts_with("translation.deepl.")
        || field.starts_with("translation.google.")
        || field.starts_with("translation.bergamot.")
    {
        Some(SettingsPage::Translation)
    } else if field.starts_with("pipeline.")
        || field.starts_with("ocr.")
        || field.starts_with("translation.")
        || field.starts_with("dialogue.")
        || field.starts_with("overlay.")
    {
        Some(SettingsPage::Advanced)
    } else if field.starts_with("setup.") {
        Some(SettingsPage::Setup)
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SaveState {
    Saved,
    Saving,
    Error(String),
}

pub(crate) fn save_state(draft: &SettingsDraft) -> SaveState {
    if let Some(error) = draft.last_error_message() {
        SaveState::Error(error)
    } else if draft.is_dirty() {
        SaveState::Saving
    } else {
        SaveState::Saved
    }
}

fn settings_viewport(language: Language) -> egui::ViewportBuilder {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/overglot.png"))
        .expect("embedded settings icon is a valid PNG");
    egui::ViewportBuilder::default()
        .with_inner_size(theme::DEFAULT_WINDOW_SIZE)
        .with_min_inner_size(theme::MIN_WINDOW_SIZE)
        .with_title(Key::AppTitle.text(language))
        .with_app_id("overglot")
        .with_icon(icon)
}

pub(crate) fn interface_language_label(language: Language, option: UiLanguage) -> &'static str {
    match option {
        UiLanguage::System => Key::InterfaceLanguageSystem.text(language),
        UiLanguage::Russian => Key::InterfaceLanguageRussian.text(language),
        UiLanguage::English => Key::InterfaceLanguageEnglish.text(language),
    }
}

fn select_interface_language(
    draft: &mut SettingsDraft,
    language: &mut Language,
    selected: UiLanguage,
) {
    if draft.config().ui.language != selected {
        draft.edit(|config| config.ui.language = selected);
        *language = resolve(selected);
    }
}

/// Opens the settings window on the calling thread. The runtime must keep the
/// capture session and pipeline on their own threads; the UI observes picker
/// status and sends commands through a channel.
pub fn run_settings(
    controller: SettingsController,
    handles: SettingsHandles,
) -> eframe::Result<()> {
    let language = resolve(controller.config().ui.language);
    let mut options = eframe::NativeOptions {
        viewport: settings_viewport(language),
        ..Default::default()
    };
    // The runtime owns the main thread. Winit can run its event loop on the
    // settings thread on Linux once this hazard flag is disabled.
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use winit::platform::{wayland::EventLoopBuilderExtWayland, x11::EventLoopBuilderExtX11};
        options.event_loop_builder = Some(Box::new(|builder| {
            EventLoopBuilderExtWayland::with_any_thread(builder, true);
            EventLoopBuilderExtX11::with_any_thread(builder, true);
        }));
    }
    eframe::run_native(
        "Overglot settings",
        options,
        Box::new(move |cc| Ok(Box::new(SettingsApp::new(cc, controller, handles)))),
    )
}

struct SettingsApp {
    controller: SettingsController,
    draft: SettingsDraft,
    language: Language,
    page: SettingsPage,
    preview: preview::OverlayPreview,
    outputs: Vec<OutputInfo>,
    picker: SharedPickerUiState,
    picker_revision: u64,
    picker_message: Option<String>,
    standalone_picker: Option<PickerSession>,
    positioner_message: Option<String>,
    standalone_positioner: Option<PositionSession>,
    positioner_kwin: Option<KwinCaptureExclusion>,
    positioner_baseline: Option<OverlayPosition>,
    positioner_wait_started: Option<Instant>,
    commands: CommandSink,
    capture_granted: Arc<AtomicBool>,
    grant_renewal_pending: bool,
    capture_events: Option<Receiver<Result<ControlReply, ControlError>>>,
    position_events: Option<Receiver<Result<ControlReply, ControlError>>>,
    last_capture_request: Option<Instant>,
    paused: Arc<AtomicBool>,
    controls_enabled: bool,
    runtime_picker: bool,
    runtime_status: Arc<Mutex<String>>,
    api_key_input: String,
    gigachat_key_input: String,
    deepl_key_input: String,
    /// Whether the target-language picker shows the custom-code field.
    target_language_custom: bool,
    /// Which engine's settings panel is shown on the Translation page.
    translation_panel: EngineKind,
    /// The last Ollama reachability result from the manual probe.
    ollama_probe: Option<Result<(), String>>,
    /// Receiver for a manual probe that is running off the UI thread.
    ollama_probe_events: Option<Receiver<crate::runtime::engines::EngineHealth>>,
    /// The language pair whose bergamot package the management section acts
    /// on, in `source-target` form.
    bergamot_pair: String,
    bergamot: BergamotUi,
    bergamot_models: Arc<BergamotModels>,
    bergamot_events: Option<Receiver<BergamotModelEvent>>,
    engine: EngineUi,
    engine_catalog: EngineCatalog,
    engine_events: Option<Receiver<EngineEvent>>,
    profile_name_input: String,
    profile_rename_input: String,
    profile_rename_editing: bool,
    /// Multiline editor buffer for the active profile's OCR filters.
    filter_patterns_input: String,
    profile_delete: Option<String>,
    profile_error: Option<String>,
    profile_notice: Option<String>,
    last_profile_check: Instant,
    font_families: &'static [String],
    font_filter: String,
    model: ModelUi,
    manager: Option<Arc<ModelManager>>,
    model_events: Option<Receiver<ModelEvent>>,
    models_ready: bool,
    model_error: Option<String>,
    status: Option<String>,
}

impl SettingsApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        controller: SettingsController,
        handles: SettingsHandles,
    ) -> Self {
        theme::configure(&cc.egui_ctx);
        *handles
            .repaint
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(cc.egui_ctx.clone());
        let (manager, model_error) = match ModelManifest::bundled() {
            Ok(manifest) => (
                Some(Arc::new(ModelManager::new(
                    overglot_ocr::models::default_models_root(),
                    manifest,
                ))),
                None,
            ),
            Err(error) => (None, Some(error.to_string())),
        };
        let active_profile_name = controller.active_profile_name().to_owned();
        let language = resolve(controller.config().ui.language);
        let filter_patterns_input =
            filter_patterns_text(&controller.config().pipeline.filter_patterns);
        let mut app = Self {
            draft: SettingsDraft::new(controller.config()),
            language,
            page: SettingsPage::Overview,
            preview: preview::OverlayPreview::new(),
            outputs: query_outputs().unwrap_or_default(),
            picker: handles.picker,
            picker_revision: 0,
            picker_message: None,
            standalone_picker: None,
            positioner_message: None,
            standalone_positioner: None,
            positioner_kwin: None,
            positioner_baseline: None,
            positioner_wait_started: None,
            controller,
            commands: handles.commands,
            capture_granted: handles.capture_granted,
            grant_renewal_pending: false,
            capture_events: None,
            position_events: None,
            last_capture_request: None,
            paused: handles.paused,
            controls_enabled: handles.controls_enabled,
            runtime_picker: handles.runtime_picker,
            runtime_status: handles.runtime_status,
            api_key_input: String::new(),
            gigachat_key_input: String::new(),
            deepl_key_input: String::new(),
            target_language_custom: false,
            translation_panel: EngineKind::OpenAi,
            ollama_probe: None,
            ollama_probe_events: None,
            bergamot_pair: String::new(),
            bergamot: BergamotUi::new(),
            bergamot_models: Arc::new(BergamotModels::with_default_registry(
                overglot_bergamot::default_bergamot_root(),
            )),
            bergamot_events: None,
            engine: EngineUi::new(),
            engine_catalog: EngineCatalog::with_default_source(),
            engine_events: None,
            profile_name_input: String::new(),
            profile_rename_input: active_profile_name,
            profile_rename_editing: false,
            filter_patterns_input,
            profile_delete: None,
            profile_error: None,
            profile_notice: None,
            last_profile_check: Instant::now(),
            font_families: overglot_overlay::layout::font_families(),
            font_filter: String::new(),
            model: ModelUi::new(),
            manager,
            model_events: None,
            models_ready: false,
            model_error,
            status: None,
        };
        app.refresh_models();
        app.translation_panel = app.draft.config().translation.primary();
        app.sync_bergamot_pair();
        app.refresh_engine();
        app.page = initial_page(!app.setup_facts().is_complete());
        app
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let bindings = [
            (egui::Key::Num1, SettingsPage::Overview),
            (egui::Key::Num2, SettingsPage::Profiles),
            (egui::Key::Num3, SettingsPage::Translation),
            (egui::Key::Num4, SettingsPage::Capture),
            (egui::Key::Num5, SettingsPage::Overlay),
            (egui::Key::Num6, SettingsPage::Advanced),
            (egui::Key::Num7, SettingsPage::Setup),
        ];
        for (key, page) in bindings {
            if ctx.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, key)) {
                if page == SettingsPage::Setup && !self.setup_incomplete() {
                    continue;
                }
                self.page = page;
                self.status = None;
            }
        }
    }

    fn send(&self, command: UiCommand) -> Result<ControlReply, ControlError> {
        self.commands.send(command)
    }

    fn request_capture_with_feedback(&mut self) {
        if self.capture_events.is_some() {
            return;
        }
        let now = Instant::now();
        if self
            .last_capture_request
            .is_some_and(|last| now.duration_since(last) < Duration::from_millis(500))
        {
            return;
        }
        self.last_capture_request = Some(now);
        self.capture_events = Some(self.commands.send_capture_async());
        self.status = Some(Key::CaptureRequesting.text(self.language).to_owned());
    }

    fn poll_capture_reply(&mut self) {
        let Some(result) = self
            .capture_events
            .as_ref()
            .map(|receiver| receiver.try_recv())
        else {
            return;
        };
        match result {
            Ok(Ok(ControlReply::Capture(reply))) => {
                self.status = Some(capture_feedback(self.language, &reply));
                self.capture_events = None;
            }
            Ok(Ok(ControlReply::Error(error))) => {
                self.status =
                    Some(Key::CaptureStartFailed.format(self.language, &[("error", &error)]));
                self.capture_events = None;
            }
            Ok(Ok(ControlReply::Status(status))) => {
                self.status = Some(status);
                self.capture_events = None;
            }
            Ok(Ok(ControlReply::Ok)) => {
                self.status = Some(Key::CaptureRequestSent.text(self.language).to_owned());
                self.capture_events = None;
            }
            Ok(Err(error)) => {
                self.status = Some(
                    Key::RuntimeUnreachable.format(self.language, &[("error", &error.to_string())]),
                );
                self.capture_events = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.status = Some(Key::RuntimeNoResponse.text(self.language).to_owned());
                self.capture_events = None;
            }
        }
    }

    fn runtime_status_text(&self) -> String {
        self.runtime_status
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    fn setup_facts(&self) -> SetupFacts {
        let config = self.draft.config();
        SetupFacts {
            capture_granted: self.capture_granted.load(Ordering::SeqCst),
            region_confirmed: config.setup.region_confirmed,
            languages_confirmed: config.setup.languages_confirmed,
            credential_present: config.primary_engine_ready()
                || !self.api_key_input.trim().is_empty()
                || !self.gigachat_key_input.trim().is_empty()
                || !self.deepl_key_input.trim().is_empty(),
            models_ready: self.models_ready,
        }
    }

    fn setup_incomplete(&self) -> bool {
        !self.setup_facts().is_complete()
    }

    fn save_state(&self) -> SaveState {
        save_state(&self.draft)
    }

    fn refresh_models(&mut self) {
        let Some(manager) = &self.manager else {
            return;
        };
        let status = manager.status();
        self.models_ready = manager.verify().is_ok();
        if status == overglot_ocr::models::ModelStatus::Ready && !self.models_ready {
            self.model.set_error("model checksum verification failed");
        } else {
            self.model.refresh(&status);
        }
    }

    fn start_download(&mut self) {
        if !self.model.begin_download() {
            return;
        }
        let Some(manager) = self.manager.clone() else {
            self.model.set_error(
                self.model_error
                    .clone()
                    .unwrap_or_else(|| "no manifest".into()),
            );
            return;
        };
        let (sender, receiver) = mpsc::channel();
        self.model_events = Some(receiver);
        thread::spawn(move || {
            let result = manager.install_with_progress(
                &HttpDownloader::new(),
                true,
                &mut |file, done, total| {
                    let _ = sender.send(ModelEvent::Progress {
                        file: file.to_owned(),
                        done,
                        total,
                    });
                },
            );
            let _ = sender.send(ModelEvent::Finished(result));
        });
    }

    fn remove_models(&mut self) {
        if !self.model.begin_remove() {
            return;
        }
        let Some(manager) = &self.manager else {
            self.model.set_error("no manifest");
            return;
        };
        let result = manager.remove();
        self.model.remove_finished(&result);
        self.refresh_models();
        let _ = self.send(UiCommand::SettingsChanged);
    }

    /// The pair the bergamot section acts on: the configured target language
    /// with the recognized source the user picked.
    fn sync_bergamot_pair(&mut self) {
        if self.bergamot_pair.is_empty() {
            let target = self
                .draft
                .config()
                .general
                .target_language
                .trim()
                .to_owned();
            let source = match self.draft.config().general.source_language {
                overglot_core::SourceLanguage::Ja => "ja",
                _ => "en",
            };
            self.bergamot_pair = format!("{source}-{target}");
            self.refresh_bergamot();
        }
    }

    fn refresh_bergamot(&mut self) {
        let pair = self.bergamot_pair.clone();
        if pair.is_empty() {
            return;
        }
        let rows = plan_rows(&self.bergamot_models, &pair);
        self.bergamot.refresh_plan(&pair, &rows);
    }

    fn start_bergamot_download(&mut self) {
        let pair = self.bergamot_pair.clone();
        if pair.is_empty() || !self.bergamot.begin_download(&pair) {
            return;
        }
        let legs: Vec<String> = self
            .bergamot_models
            .package_plan(&pair)
            .packages()
            .into_iter()
            .map(|(leg, _)| leg.to_owned())
            .collect();
        if legs.is_empty() {
            self.bergamot
                .set_error(format!("no model package is published for the {pair} pair"));
            return;
        }
        let models = Arc::clone(&self.bergamot_models);
        let (sender, receiver) = mpsc::channel();
        self.bergamot_events = Some(receiver);
        thread::spawn(move || {
            let downloader = BergamotDownloader::new();
            for leg in legs {
                let result = models.install_with_progress(
                    &leg,
                    &downloader,
                    true,
                    &mut |file, done, total| {
                        let _ = sender.send(BergamotModelEvent::Progress {
                            pair: pair.clone(),
                            file: format!("{leg}: {file}"),
                            done,
                            total,
                        });
                    },
                );
                if let Err(error) = result {
                    let _ = sender.send(BergamotModelEvent::Finished {
                        pair,
                        result: Err(error),
                    });
                    return;
                }
            }
            let _ = sender.send(BergamotModelEvent::Finished {
                pair,
                result: Ok(()),
            });
        });
    }

    fn remove_bergamot(&mut self) {
        let pair = self.bergamot_pair.clone();
        if pair.is_empty() || !self.bergamot.begin_remove(&pair) {
            return;
        }
        let legs: Vec<String> = self
            .bergamot_models
            .package_plan(&pair)
            .packages()
            .into_iter()
            .map(|(leg, _)| leg.to_owned())
            .collect();
        let result = legs
            .iter()
            .try_for_each(|leg| self.bergamot_models.remove(leg));
        self.bergamot.remove_finished(&pair, &result);
        self.refresh_bergamot();
        let _ = self.send(UiCommand::SettingsChanged);
    }

    fn poll_bergamot(&mut self) {
        let mut finished = None;
        let mut disconnected = false;
        if let Some(receiver) = &self.bergamot_events {
            loop {
                match receiver.try_recv() {
                    Ok(BergamotModelEvent::Progress {
                        pair,
                        file,
                        done,
                        total,
                    }) => self.bergamot.progress(&pair, file, done, total),
                    Ok(BergamotModelEvent::Finished { pair, result }) => {
                        finished = Some((pair, result));
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if let Some((pair, result)) = finished {
            self.bergamot_events = None;
            self.bergamot.download_finished(&pair, &result);
            if result.is_ok() {
                self.refresh_bergamot();
                let _ = self.send(UiCommand::SettingsChanged);
                self.status = Some(Key::BergamotModelReady.text(self.language).to_owned());
            }
            return;
        }
        if disconnected && self.bergamot.is_busy() {
            self.bergamot_events = None;
            self.bergamot.set_error(
                Key::BergamotModelsWorkerExited
                    .text(self.language)
                    .to_owned(),
            );
        }
    }

    fn refresh_engine(&mut self) {
        let installed = resolve_engine().ok().filter(|path| path.is_file());
        let downloadable = self.engine_catalog.artifact(&current_platform()).is_some();
        self.engine.refresh(installed.as_deref(), downloadable);
    }

    fn start_engine_download(&mut self) {
        if !self.engine.begin_download() {
            return;
        }
        let catalog = self.engine_catalog.clone();
        let bin_dir = engine_dir();
        let (sender, receiver) = mpsc::channel();
        self.engine_events = Some(receiver);
        thread::spawn(move || {
            let result = install_engine(
                &catalog,
                &bin_dir,
                &BergamotDownloader::new(),
                &mut |done, total| {
                    let _ = sender.send(EngineEvent::Progress { done, total });
                },
            );
            let _ = sender.send(EngineEvent::Finished(result));
        });
    }

    fn poll_engine(&mut self) {
        let mut finished = None;
        let mut disconnected = false;
        if let Some(receiver) = &self.engine_events {
            loop {
                match receiver.try_recv() {
                    Ok(EngineEvent::Progress { done, total }) => self.engine.progress(done, total),
                    Ok(EngineEvent::Finished(result)) => {
                        finished = Some(result);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if let Some(result) = finished {
            self.engine_events = None;
            self.engine.download_finished(&result);
            if result.is_ok() {
                let _ = self.send(UiCommand::SettingsChanged);
                self.status = Some(Key::BergamotEngineInstalled.text(self.language).to_owned());
            }
            return;
        }
        if disconnected && self.engine.is_busy() {
            self.engine_events = None;
            self.engine.set_error(
                Key::BergamotEngineWorkerExited
                    .text(self.language)
                    .to_owned(),
            );
        }
    }

    fn poll_models(&mut self) {
        let mut finished = None;
        let mut disconnected = false;
        if let Some(receiver) = &self.model_events {
            loop {
                match receiver.try_recv() {
                    Ok(ModelEvent::Progress { file, done, total }) => {
                        self.model.progress(file, done, total);
                    }
                    Ok(ModelEvent::Finished(result)) => {
                        finished = Some(result);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if let Some(result) = finished {
            self.model_events = None;
            self.model.download_finished(&result);
            if result.is_ok() {
                self.refresh_models();
                let _ = self.send(UiCommand::SettingsChanged);
                self.status = Some(Key::OcrModelsReady.text(self.language).to_owned());
            }
            return;
        }
        if disconnected && self.model.is_busy() {
            self.model_events = None;
            self.model
                .set_error(Key::OcrModelsWorkerExited.text(self.language).to_owned());
        }
    }

    fn picker_snapshot(&self) -> PickerUiState {
        self.picker
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    fn picker_active(&self) -> bool {
        self.standalone_picker.is_some() || (self.runtime_picker && self.picker_snapshot().active)
    }

    fn picker_status(&self) -> Option<String> {
        if self.standalone_picker.is_some() {
            return self
                .picker_message
                .clone()
                .or_else(|| Some(Key::PickerInstruction.text(self.language).to_owned()));
        }
        if self.runtime_picker {
            let snapshot = self.picker_snapshot();
            snapshot.status.or_else(|| self.picker_message.clone())
        } else {
            self.picker_message.clone()
        }
    }

    fn picker_message_is_error(&self) -> bool {
        self.picker_status()
            .is_some_and(|message| picker_error_message(&message))
    }

    fn poll_picker(&mut self, ctx: &egui::Context) {
        if let Some(session) = self.standalone_picker.as_mut() {
            if let Some(result) = session.try_result() {
                self.standalone_picker = None;
                match result {
                    Ok(PickerOutcome::Confirmed(region)) => {
                        match self.controller.set_region(region.clone()) {
                            Ok(()) => {
                                self.draft.apply_saved_region(region);
                                self.picker_message =
                                    Some(Key::PickerSaved.text(self.language).to_owned());
                                self.status = Some(Key::PickerSaved.text(self.language).to_owned());
                                let _ = self.send(UiCommand::SettingsChanged);
                            }
                            Err(error) => {
                                self.picker_message = Some(
                                    Key::PickerSaveFailed
                                        .format(self.language, &[("error", &error.to_string())]),
                                );
                            }
                        }
                    }
                    Ok(PickerOutcome::Cancelled) => {
                        self.picker_message =
                            Some(Key::PickerCancelled.text(self.language).to_owned());
                        self.status =
                            Some(Key::PickerRegionUnchanged.text(self.language).to_owned());
                    }
                    Err(error) => {
                        self.picker_message = Some(error.to_string());
                    }
                }
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_millis(50));
                return;
            }
        }

        if !self.runtime_picker {
            return;
        }
        let snapshot = self.picker_snapshot();
        if snapshot.revision != self.picker_revision {
            self.picker_revision = snapshot.revision;
            self.controller.reload();
            self.draft
                .apply_saved_region(self.controller.config().region.clone());
            self.status = snapshot.status.clone();
        }
        if snapshot.status.is_some() {
            self.picker_message = snapshot.status;
        }
        if snapshot.active {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    fn begin_region_selection(&mut self) {
        if self.picker_active() {
            return;
        }
        let was_dirty = self.draft.is_dirty();
        if !self.draft.save(&mut self.controller) {
            self.picker_message = Some(Key::PickerDirty.text(self.language).to_owned());
            return;
        }
        if was_dirty {
            let _ = self.send(UiCommand::SettingsChanged);
        }
        if self.runtime_picker {
            let _ = self.send(UiCommand::PickRegion);
            self.picker_message = Some(Key::PickerOpening.text(self.language).to_owned());
            return;
        }

        let outputs = match query_outputs() {
            Ok(outputs) => outputs,
            Err(error) => {
                self.picker_message = Some(
                    Key::PickerUnavailable.format(self.language, &[("error", &error.to_string())]),
                );
                return;
            }
        };
        self.outputs = outputs.clone();
        let config = self.draft.config().clone();
        match picker_request(
            &outputs,
            config.capture.output.as_deref(),
            None,
            None,
            config.region,
            self.language,
        )
        .and_then(PickerSession::start)
        {
            Ok(session) => {
                self.standalone_picker = Some(session);
                self.picker_message = Some(Key::PickerInstruction.text(self.language).to_owned());
            }
            Err(error) => {
                self.picker_message = Some(error.to_string());
            }
        }
    }

    fn begin_position_selection(&mut self) {
        if self.standalone_positioner.is_some() || self.positioner_baseline.is_some() {
            self.positioner_message =
                Some(Key::PositionerAlreadyOpen.text(self.language).to_owned());
            return;
        }
        let was_dirty = self.draft.is_dirty();
        if !self.draft.save(&mut self.controller) {
            self.positioner_message = Some(Key::PositionerDirty.text(self.language).to_owned());
            return;
        }
        if was_dirty {
            let _ = self.send(UiCommand::SettingsChanged);
        }

        if self.controls_enabled {
            if self.position_events.is_some() {
                self.positioner_message =
                    Some(Key::PositionerOpening.text(self.language).to_owned());
                return;
            }
            self.position_events = Some(self.commands.send_position_async());
            self.positioner_message = Some(Key::PositionerOpening.text(self.language).to_owned());
            return;
        }

        let config = self.draft.config().clone();
        let outputs = match query_outputs() {
            Ok(outputs) => outputs,
            Err(error) => {
                self.positioner_message = Some(
                    Key::PositionerUnavailable
                        .format(self.language, &[("error", &error.to_string())]),
                );
                return;
            }
        };
        let output = match resolve_picker_output(&outputs, config.capture.output.as_deref(), None) {
            Ok(output) => output,
            Err(error) => {
                self.positioner_message = Some(error.to_string());
                return;
            }
        };
        let region = match config
            .region
            .to_pixel_rect(output.logical_width(), output.logical_height())
        {
            Ok(region) => region,
            Err(error) => {
                self.positioner_message = Some(
                    Key::RegionUnavailable.format(self.language, &[("error", &error.to_string())]),
                );
                return;
            }
        };
        if self.positioner_kwin.is_none() {
            match KwinCaptureExclusion::start() {
                Ok(bridge) => self.positioner_kwin = Some(bridge),
                Err(error) => {
                    self.positioner_message = Some(
                        Key::PositionerNeedsKWin
                            .format(self.language, &[("error", &error.to_string())]),
                    );
                    return;
                }
            }
        }
        let panel = sample_panel(&config.overlay.style);
        let request = match crate::overlay_positioner::request(
            output,
            region,
            config.overlay.style.clone(),
            config.overlay.position,
            panel,
            self.language,
        ) {
            Ok(request) => request,
            Err(error) => {
                self.positioner_kwin = None;
                self.positioner_message = Some(error.to_string());
                return;
            }
        };
        match PositionSession::start(request) {
            Ok(session) => {
                self.standalone_positioner = Some(session);
                self.positioner_message = Some(Key::PositionerDrag.text(self.language).to_owned());
            }
            Err(error) => {
                self.positioner_kwin = None;
                self.positioner_message = Some(error.to_string());
            }
        }
    }

    fn poll_position_reply(&mut self, ctx: &egui::Context) {
        let Some(receiver) = self.position_events.as_ref() else {
            return;
        };
        match receiver.try_recv() {
            Ok(Ok(ControlReply::Ok)) => {
                self.position_events = None;
                self.positioner_baseline = Some(self.controller.config().overlay.position);
                self.positioner_wait_started = Some(Instant::now());
                self.positioner_message =
                    Some(Key::PositionerInProgress.text(self.language).to_owned());
                ctx.request_repaint();
            }
            Ok(Ok(ControlReply::Error(error))) => {
                self.position_events = None;
                self.positioner_message = Some(
                    Key::PositionerOpenFailed
                        .format(self.language, &[("error", &error.to_string())]),
                );
            }
            Ok(Ok(other)) => {
                self.position_events = None;
                self.positioner_message = Some(
                    Key::UnexpectedReply.format(self.language, &[("other", &format!("{other:?}"))]),
                );
            }
            Ok(Err(error)) => {
                self.position_events = None;
                self.positioner_message = Some(
                    Key::RuntimeUnreachable.format(self.language, &[("error", &error.to_string())]),
                );
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            Err(TryRecvError::Disconnected) => {
                self.position_events = None;
                self.positioner_message =
                    Some(Key::RuntimeNoResponse.text(self.language).to_owned());
            }
        }
    }

    fn poll_positioner(&mut self, ctx: &egui::Context) {
        if let Some(session) = self.standalone_positioner.as_mut() {
            if let Some(result) = session.try_result() {
                self.standalone_positioner = None;
                self.positioner_kwin = None;
                match result {
                    Ok(PositionOutcome::Confirmed(position)) => {
                        let current = self.draft.config().overlay.position;
                        let saved = OverlayPosition {
                            placement: overglot_core::OverlayPlacement::Manual,
                            gap_px: current.gap_px,
                            manual: Some(position),
                        };
                        match self.controller.set_overlay_position(saved) {
                            Ok(()) => {
                                self.draft.apply_saved_position(saved);
                                self.positioner_message =
                                    Some(Key::PositionerSaved.text(self.language).to_owned());
                                self.status =
                                    Some(Key::PositionerSaved.text(self.language).to_owned());
                                let _ = self.send(UiCommand::SettingsChanged);
                            }
                            Err(error) => {
                                self.positioner_message = Some(
                                    Key::PositionerSaveFailed
                                        .format(self.language, &[("error", &error.to_string())]),
                                );
                            }
                        }
                    }
                    Ok(PositionOutcome::Cancelled) => {
                        self.positioner_message =
                            Some(Key::PositionerCancelled.text(self.language).to_owned());
                    }
                    Err(error) => {
                        self.positioner_message = Some(error.to_string());
                    }
                }
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_millis(50));
                return;
            }
        }

        let Some(baseline) = self.positioner_baseline else {
            return;
        };
        let started = self.positioner_wait_started.unwrap_or_else(Instant::now);
        if started.elapsed() < Duration::from_millis(500) {
            ctx.request_repaint_after(Duration::from_millis(500));
            return;
        }
        if started.elapsed() > Duration::from_secs(60) {
            self.positioner_baseline = None;
            self.positioner_wait_started = None;
            self.positioner_message =
                Some(Key::PositionerNotFinished.text(self.language).to_owned());
            ctx.request_repaint();
            return;
        }
        self.controller.reload();
        let current = self.controller.config().overlay.position;
        if current != baseline {
            self.draft.apply_saved_position(current);
            self.positioner_baseline = None;
            self.positioner_wait_started = None;
            self.positioner_message = Some(Key::PositionerSaved.text(self.language).to_owned());
            self.status = Some(Key::PositionerSaved.text(self.language).to_owned());
            ctx.request_repaint();
        } else if self.controller.active_profile_slug() != self.draft.profile_slug() {
            self.positioner_baseline = None;
            self.positioner_wait_started = None;
        }
    }

    fn confirm_languages(&mut self) {
        self.draft
            .edit(|config| config.setup.languages_confirmed = true);
        if self.draft.save(&mut self.controller) {
            let _ = self.send(UiCommand::SettingsChanged);
            self.status = Some(Key::LanguagePairConfirmed.text(self.language).to_owned());
        }
    }

    fn poll_profile_changes(&mut self) {
        if self.last_profile_check.elapsed() < Duration::from_millis(750) {
            return;
        }
        self.last_profile_check = Instant::now();
        self.controller.reload();
        let token_present = self.controller.config().capture.restore_token.is_some();
        let runtime = self.runtime_status_text();
        let granted = grant_state(token_present, &runtime);
        self.capture_granted.store(granted, Ordering::SeqCst);
        self.grant_renewal_pending = needs_grant_renewal(granted, &runtime);
        let capture_feedback_pending = [
            Key::CaptureRequesting,
            Key::CaptureStarted,
            Key::CaptureRestoring,
            Key::CaptureRequestSent,
        ]
        .iter()
        .any(|key| self.status.as_deref() == Some(key.text(self.language)));
        if matches!(
            TrayStatus::from_code(runtime.trim()),
            TrayStatus::Capturing | TrayStatus::Translating | TrayStatus::Showing
        ) && capture_feedback_pending
        {
            self.status = None;
        }
        if self.controller.active_profile_slug() != self.draft.profile_slug() {
            if self.draft.is_dirty() {
                self.profile_error =
                    Some(Key::ProfileChangedExternally.text(self.language).to_owned());
            } else {
                self.draft = SettingsDraft::new(self.controller.config());
                self.language = resolve(self.draft.config().ui.language);
                self.filter_patterns_input =
                    filter_patterns_text(&self.draft.config().pipeline.filter_patterns);
                self.target_language_custom = false;
                self.profile_rename_editing = false;
                self.profile_rename_input = self.controller.active_profile_name().to_owned();
                self.status = Some(Key::ProfileChanged.text(self.language).to_owned());
            }
        }
    }

    fn page_header(&mut self, ui: &mut egui::Ui) {
        let page = self.page;
        ui.horizontal_top(|ui| {
            theme::page_icon(ui, page.icon());
            ui.add_space(6.0);
            ui.vertical(|ui| {
                theme::page_header(ui, page.label(self.language), page.subtitle(self.language));
            });
        });
        ui.add_space(14.0);
    }

    fn save_indicator(&self, ui: &mut egui::Ui) {
        let state = self.save_state();
        let (label, color, detail) = match &state {
            SaveState::Saved => (Key::CommonSaved.text(self.language), theme::SUCCESS, None),
            SaveState::Saving => (Key::CommonSaving.text(self.language), theme::WARNING, None),
            SaveState::Error(error) => (
                Key::CommonError.text(self.language),
                theme::ERROR,
                Some(error),
            ),
        };
        let response = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                theme::status_dot(ui, color);
                ui.label(RichText::new(label).small().color(theme::MUTED));
            })
            .response;
        if let Some(detail) = detail {
            let _ = response.on_hover_text(detail);
        }
    }

    fn profile_menu(&mut self, ui: &mut egui::Ui) {
        let profiles = self.controller.profile_summaries();
        let active_name = self.controller.active_profile_name().to_owned();
        let mut chosen: Option<String> = None;
        let mut manage = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
            ui.painter()
                .circle_filled(rect.center(), 3.5, theme::ACCENT);
            ui.menu_button(RichText::new(active_name).color(theme::TEXT), |ui| {
                ui.set_min_width(240.0);
                ui.label(
                    RichText::new(Key::NavProfiles.text(self.language))
                        .small()
                        .color(theme::FAINT),
                );
                ui.add_space(2.0);
                for summary in &profiles {
                    if summary.valid {
                        if ui.selectable_label(summary.active, &summary.name).clicked() {
                            chosen = Some(summary.slug.clone());
                            ui.close();
                        }
                    } else {
                        ui.label(
                            RichText::new(&summary.name)
                                .color(theme::MUTED)
                                .strikethrough(),
                        );
                        ui.label(
                            RichText::new(Key::ProfilesFileError.text(self.language))
                                .small()
                                .color(theme::ERROR),
                        );
                    }
                }
                ui.separator();
                if ui.button(Key::CommonManage.text(self.language)).clicked() {
                    manage = true;
                    ui.close();
                }
            });
        });
        if let Some(slug) = chosen {
            self.select_profile_from_ui(&slug);
        }
        if manage {
            self.page = SettingsPage::Profiles;
            self.status = None;
        }
    }

    fn global_banner(&mut self, ui: &mut egui::Ui) -> bool {
        if let Some(error) = self.draft.last_error_message() {
            let target = self.draft.last_error_field().and_then(page_for_field);
            let mut go_to = false;
            Frame::new()
                .fill(theme::ERROR.gamma_multiply(0.12))
                .stroke(Stroke::new(1.0, theme::ERROR.gamma_multiply(0.45)))
                .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let error_text =
                            Key::SaveFailed.format(self.language, &[("error", &error)]);
                        ui.add(
                            egui::Label::new(RichText::new(error_text).color(theme::ERROR)).wrap(),
                        );
                        if let Some(target) = target
                            && target != self.page
                            && ui
                                .button(Key::CommonOpenSection.text(self.language))
                                .clicked()
                        {
                            go_to = true;
                        }
                    });
                });
            if go_to && let Some(target) = target {
                self.page = target;
            }
            return true;
        }
        let runtime = self.runtime_status_text();
        if let TrayStatus::Error(detail) = TrayStatus::from_code(runtime.trim()) {
            theme::banner(
                ui,
                &Key::StatusError.format(self.language, &[("detail", &detail)]),
                theme::ERROR,
            );
            return true;
        }
        if !self.controller.warnings().is_empty() {
            let count = self.controller.warnings().len().to_string();
            let text = Key::ConfigWarningsCount.format(self.language, &[("count", &count)]);
            theme::banner(ui, &text, theme::WARNING);
            return true;
        }
        false
    }

    fn inline_error(&self, ui: &mut egui::Ui, prefix: &str) {
        let matches = self
            .draft
            .last_error_field()
            .is_some_and(|field| field == prefix || field.starts_with(prefix));
        if matches && let Some(message) = self.draft.last_error_message() {
            ui.label(
                RichText::new(Key::SaveInvalid.format(self.language, &[("error", &message)]))
                    .small()
                    .color(theme::ERROR),
            );
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let show_setup_chip = ui.available_width() >= 700.0;
        ui.horizontal(|ui| {
            let (label, color) = runtime_compact(
                self.language,
                self.paused.load(Ordering::SeqCst),
                &self.runtime_status_text(),
            );
            theme::status_chip_dot(ui, &label, color);
            if show_setup_chip && self.setup_incomplete() {
                theme::status_chip(
                    ui,
                    Key::NavigationIncomplete.text(self.language),
                    theme::WARNING,
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button(
                    RichText::new(Key::CommonMore.text(self.language)).color(theme::MUTED),
                    |ui| {
                        if ui
                            .button(Key::CommonOpenConfigFolder.text(self.language))
                            .clicked()
                        {
                            if let Some(dir) = self.controller.path().parent() {
                                let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
                            }
                            ui.close();
                        }
                        if ui.button(Key::CommonQuit.text(self.language)).clicked() {
                            let _ = self.send(UiCommand::Quit);
                            ui.close();
                        }
                    },
                );
                let paused = self.paused.load(Ordering::SeqCst);
                let enabled = self.controls_enabled;
                ui.add_enabled_ui(enabled, |ui| {
                    let response = if paused {
                        theme::primary_button(ui, Key::CommonResume.text(self.language))
                    } else {
                        theme::secondary_button(ui, Key::CommonPause.text(self.language))
                    };
                    if response.clicked() {
                        let _ = self.send(if paused {
                            UiCommand::Resume
                        } else {
                            UiCommand::Pause
                        });
                    }
                });
                self.profile_menu(ui);
                self.save_indicator(ui);
            });
        });
        let rect = ui.max_rect();
        ui.painter().hline(
            rect.x_range(),
            rect.bottom() + 11.0,
            Stroke::new(1.0, theme::BORDER),
        );
    }

    fn setup_callout(&mut self, ui: &mut egui::Ui) {
        let facts = self.setup_facts();
        let remaining = facts.remaining();
        let total = SetupItem::ALL.len();
        let done = total - remaining.len();
        let selected = self.page == SettingsPage::Setup;
        let mut open = false;
        let width = ui.available_width();
        Frame::new()
            .fill(if selected {
                theme::ACCENT_SOFT
            } else {
                theme::SURFACE_ALT
            })
            .stroke(Stroke::new(
                1.0,
                if selected {
                    theme::ACCENT.gamma_multiply(0.55)
                } else {
                    theme::BORDER
                },
            ))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_min_width((width - 24.0).max(0.0));
                ui.horizontal(|ui| {
                    theme::icon_widget(ui, theme::Icon::Setup, 15.0, theme::ACCENT);
                    let values = [("done", done.to_string()), ("total", total.to_string())];
                    ui.label(
                        RichText::new(Key::NavSetupProgress.format(
                            self.language,
                            &[("done", &values[0].1), ("total", &values[1].1)],
                        ))
                        .small()
                        .strong()
                        .color(theme::TEXT),
                    );
                });
                ui.add_space(3.0);
                theme::progress_line(ui, done as f32 / total as f32, theme::ACCENT);
                if !selected {
                    ui.add_space(3.0);
                    if theme::link_button(ui, Key::NavSetupOpen.text(self.language)).clicked() {
                        open = true;
                    }
                }
            });
        if open {
            self.page = SettingsPage::Setup;
            self.status = None;
        }
        ui.add_space(10.0);
    }

    fn navigation(&mut self, ui: &mut egui::Ui) {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                self.app_mark(ui);
                ui.add_space(9.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(
                        RichText::new("Overglot")
                            .size(17.0)
                            .strong()
                            .color(theme::TEXT),
                    );
                    ui.label(
                        RichText::new(Key::NavSettingsCaption.text(self.language))
                            .size(11.0)
                            .color(theme::FAINT),
                    );
                });
            });
            ui.add_space(14.0);
            if self.setup_incomplete() {
                self.setup_callout(ui);
            }
            let mut go_to = None;
            for group in NavGroup::ALL {
                theme::nav_group_label(ui, group.label(self.language));
                for page in group.pages() {
                    let selected = self.page == *page;
                    let response =
                        theme::nav_item(ui, page.icon(), page.label(self.language), selected, None);
                    if response.clicked() {
                        go_to = Some(*page);
                    }
                }
            }
            if let Some(page) = go_to {
                self.page = page;
                self.status = None;
            }
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                if theme::icon_button(
                    ui,
                    theme::Icon::Folder,
                    true,
                    Key::CommonOpenConfigFolder.text(self.language),
                )
                .clicked()
                    && let Some(dir) = self.controller.path().parent()
                {
                    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
                }
                ui.label(
                    RichText::new(format!("v{}", overglot_core::VERSION))
                        .small()
                        .color(theme::FAINT),
                );
                ui.add_space(2.0);
            });
        });
    }

    fn app_mark(&self, ui: &mut egui::Ui) {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(9), theme::ACCENT_SOFT);
        painter.rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.5)),
            egui::StrokeKind::Inside,
        );
        let left = rect.left() + 8.0;
        let right = rect.right() - 8.0;
        painter.line_segment(
            [
                egui::pos2(left, rect.top() + 10.0),
                egui::pos2(right, rect.top() + 10.0),
            ],
            Stroke::new(2.0, theme::TEXT),
        );
        painter.line_segment(
            [
                egui::pos2(left, rect.top() + 17.0),
                egui::pos2(left + 13.0, rect.top() + 17.0),
            ],
            Stroke::new(2.0, theme::TEXT),
        );
        painter.line_segment(
            [
                egui::pos2(left, rect.top() + 24.0),
                egui::pos2(right - 2.0, rect.top() + 24.0),
            ],
            Stroke::new(2.0, theme::ACCENT),
        );
    }

    fn page_content(&mut self, ui: &mut egui::Ui) {
        if self.page == SettingsPage::Setup && !self.setup_incomplete() {
            self.page = SettingsPage::Overview;
        }
        let page = self.page;
        ui.add_space(16.0);
        self.page_header(ui);
        if self.global_banner(ui) {
            ui.add_space(8.0);
        }
        if let Some(status) = self.status.clone() {
            let color = feedback_color(&status);
            if color == theme::ERROR {
                theme::banner(ui, &status, color);
            } else {
                ui.horizontal(|ui| {
                    theme::status_dot(ui, color);
                    ui.add(
                        egui::Label::new(RichText::new(status).small().color(theme::MUTED)).wrap(),
                    );
                });
            }
            ui.add_space(8.0);
        }
        match page {
            SettingsPage::Overlay => self.overlay_page(ui),
            _ => {
                ScrollArea::vertical()
                    .id_salt(page.label(self.language))
                    .scroll_bar_visibility(theme::SCROLL_BAR_VISIBILITY)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        theme::handle_page_keys(ui);
                        match page {
                            SettingsPage::Overview => self.overview_page(ui),
                            SettingsPage::Profiles => self.profiles_page(ui),
                            SettingsPage::Translation => self.translation_page(ui),
                            SettingsPage::Capture => self.capture_page(ui),
                            SettingsPage::Advanced => self.advanced_page(ui),
                            SettingsPage::Setup => self.setup_page(ui),
                            SettingsPage::Overlay => {}
                        }
                    });
            }
        }
    }
}

impl eframe::App for SettingsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_shortcuts(&ctx);
        self.poll_models();
        self.poll_bergamot();
        self.poll_engine();
        self.poll_picker(&ctx);
        self.poll_position_reply(&ctx);
        self.poll_positioner(&ctx);
        self.poll_profile_changes();
        self.poll_capture_reply();
        if self.draft.auto_save(&mut self.controller, Instant::now()) {
            let _ = self.send(UiCommand::SettingsChanged);
        }

        if ctx.input(|input| input.viewport().close_requested()) && self.draft.is_dirty() {
            if self.draft.save(&mut self.controller) {
                let _ = self.send(UiCommand::SettingsChanged);
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.status = Some(
                    Key::InvalidSettingsBeforeClose
                        .text(self.language)
                        .to_owned(),
                );
            }
        }

        egui::Panel::left("navigation")
            .exact_size(theme::SIDEBAR_WIDTH)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(theme::SIDEBAR)
                    .inner_margin(Margin::symmetric(14, 16)),
            )
            .show(ui, |ui| {
                self.navigation(ui);
                let rect = ui.max_rect();
                ui.painter().vline(
                    rect.right() + 14.0,
                    rect.y_range(),
                    Stroke::new(1.0, theme::BORDER),
                );
            });
        egui::Panel::top("toolbar")
            .frame(
                Frame::new()
                    .fill(theme::BG)
                    .inner_margin(Margin::symmetric(theme::PAGE_PADDING as i8, 12)),
            )
            .show(ui, |ui| self.toolbar(ui));
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::BG)
                    .inner_margin(Margin::symmetric(theme::PAGE_PADDING as i8, 8)),
            )
            .show(ui, |ui| self.page_content(ui));

        if self.model.is_busy()
            || self.bergamot.is_busy()
            || self.draft.is_dirty()
            || self.picker_active()
        {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        if self.capture_events.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}

fn picker_error_message(message: &str) -> bool {
    let message = message.to_ascii_lowercase();
    [
        "unavailable",
        "could not",
        "failed",
        "not connected",
        "no output",
        "several outputs",
        "choose the game monitor",
    ]
    .iter()
    .any(|needle| message.contains(needle))
}

#[cfg(test)]
mod tests {
    use super::*;
    use overglot_settings::DEFAULT_PROFILE_SLUG;

    #[test]
    fn command_sink_reports_a_missing_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let sink = CommandSink::new(dir.path().join("missing.sock"));
        assert!(sink.send(UiCommand::Pause).is_err());
    }

    #[test]
    fn grant_state_tracks_the_token_and_active_capture() {
        assert!(grant_state(true, "idle"));
        assert!(grant_state(false, "capturing"));
        assert!(grant_state(false, "translating"));
        assert!(grant_state(false, "showing"));
        assert!(!grant_state(false, "starting-capture"));
        assert!(!grant_state(false, "error:no"));
        assert!(grant_state(true, "Error: no"));
    }

    #[test]
    fn renewal_state_requires_a_missing_grant_and_an_explicit_runtime_error() {
        assert!(!needs_grant_renewal(true, "capturing"));
        assert!(!needs_grant_renewal(false, "idle"));
        assert!(needs_grant_renewal(
            false,
            "error:Game monitor changed: grant capture again"
        ));
        assert!(!needs_grant_renewal(false, "starting-capture"));
    }

    #[test]
    fn capture_permission_copy_distinguishes_missing_and_renewal() {
        assert_eq!(
            capture_permission_state(Language::Russian, false, true).0,
            "Нужно новое разрешение"
        );
        assert_eq!(
            capture_permission_state(Language::Russian, false, false).0,
            "Разрешение не получено"
        );
        assert_eq!(
            capture_permission_state(Language::English, true, false).0,
            "Permission granted"
        );
        assert!(
            capture_permission_state(Language::Russian, false, true)
                .1
                .contains("заново")
        );
    }

    #[test]
    fn capture_feedback_reports_the_runtime_outcome_in_both_languages() {
        assert!(
            capture_feedback(Language::Russian, &CaptureReply::Started)
                .contains("системный диалог")
        );
        assert!(
            capture_feedback(Language::English, &CaptureReply::Started).contains("system dialog")
        );
        assert!(
            capture_feedback(Language::Russian, &CaptureReply::StartedWithToken)
                .contains("Восстанавливаю")
        );
        assert!(
            capture_feedback(Language::English, &CaptureReply::AlreadyActive)
                .contains("already active")
        );
        assert!(
            capture_feedback(Language::Russian, &CaptureReply::Error("denied".into()))
                .contains("denied")
        );
    }

    #[test]
    fn only_a_different_explicit_monitor_needs_immediate_renewal() {
        assert!(monitor_change_needs_renewal(Some("DP-1"), Some("HDMI-A-1")));
        assert!(!monitor_change_needs_renewal(Some("DP-1"), Some("DP-1")));
        assert!(!monitor_change_needs_renewal(Some("DP-1"), None));
        assert!(!monitor_change_needs_renewal(None, Some("DP-1")));
    }

    #[test]
    fn runtime_badges_show_only_stable_states() {
        assert_eq!(
            runtime_badge(Language::Russian, false, "starting-capture"),
            Some(("Запуск захвата".into(), theme::WARNING))
        );
        assert_eq!(runtime_badge(Language::Russian, false, "capturing"), None);
        assert_eq!(runtime_badge(Language::Russian, false, "translating"), None);
        assert_eq!(runtime_badge(Language::Russian, false, "showing"), None);
        assert_eq!(
            runtime_badge(Language::Russian, false, "idle"),
            Some(("Ожидание".into(), theme::MUTED))
        );
        assert_eq!(
            runtime_badge(Language::English, false, "idle"),
            Some(("Idle".into(), theme::MUTED))
        );
        assert_eq!(
            runtime_badge(Language::Russian, true, "capturing"),
            Some(("Пауза".into(), theme::WARNING))
        );
        assert_eq!(
            runtime_badge(Language::Russian, false, "error:boom"),
            Some(("Ошибка: boom".into(), theme::ERROR))
        );
        assert_eq!(
            runtime_badge(Language::English, false, "error:boom"),
            Some(("Error: boom".into(), theme::ERROR))
        );
        assert_eq!(
            runtime_badge(Language::English, false, "legacy-status"),
            Some(("legacy-status".into(), theme::MUTED))
        );
        assert_eq!(
            runtime_badge(Language::English, false, "runtime-unavailable"),
            Some(("overglot is not running".into(), theme::MUTED))
        );
        assert_eq!(
            runtime_badge(Language::Russian, false, "runtime-unavailable"),
            Some(("overglot не запущен".into(), theme::MUTED))
        );
    }

    #[test]
    fn paused_and_renewal_checks_use_stable_codes() {
        assert!(TrayStatus::from_code("paused").is_paused());
        assert!(needs_grant_renewal(
            false,
            "error:please grant capture again for the new monitor"
        ));
        assert!(!needs_grant_renewal(
            true,
            "error:please grant capture again for the new monitor"
        ));
        assert!(!needs_grant_renewal(false, "capturing"));
    }

    #[test]
    fn picker_messages_classify_unavailable_selection_as_an_error() {
        assert!(picker_error_message(
            "On-screen region selection is unavailable: no layer shell"
        ));
        assert!(picker_error_message(
            "several outputs are connected; choose the game monitor in settings"
        ));
        assert!(!picker_error_message("Subtitle region saved"));
        assert!(!picker_error_message(
            "Opening the picker on the game screen…"
        ));
    }

    #[test]
    fn settings_viewport_uses_the_application_identity_and_icon() {
        let english = settings_viewport(Language::English);
        assert_eq!(english.app_id.as_deref(), Some("overglot"));
        assert!(english.icon.is_some());
        assert_eq!(english.title.as_deref(), Some("Overglot settings"));
        assert_eq!(
            english.inner_size.map(|size| [size.x, size.y]),
            Some(theme::DEFAULT_WINDOW_SIZE)
        );

        let russian = settings_viewport(Language::Russian);
        assert_eq!(russian.title.as_deref(), Some("Настройки Overglot"));
    }

    #[test]
    fn overview_and_profile_actions_are_localized() {
        assert_eq!(
            Key::SetupComplete.text(Language::Russian),
            "Настройка завершена"
        );
        assert_eq!(Key::SetupComplete.text(Language::English), "Setup complete");
        assert_eq!(Key::ProfilesCreate.text(Language::Russian), "Создать");
        assert_eq!(Key::ProfilesCreate.text(Language::English), "Create");
        assert_eq!(
            Key::ProfileSelected.format(Language::English, &[("name", "Elden Ring")]),
            "Profile selected: Elden Ring"
        );
        assert_eq!(
            Key::ProfileSelected.format(Language::Russian, &[("name", "Elden Ring")]),
            "Профиль выбран: Elden Ring"
        );
    }

    #[test]
    fn navigation_and_setup_labels_are_localized() {
        assert_eq!(SettingsPage::Overview.label(Language::Russian), "Обзор");
        assert_eq!(SettingsPage::Overview.label(Language::English), "Overview");
        assert_eq!(
            SettingsPage::Translation.subtitle(Language::English),
            "Languages, context, translation engines, and their order"
        );
        assert_eq!(
            pages::setup_label(
                overglot_settings::SetupItem::CapturePermission,
                Language::English
            ),
            "Capture permission"
        );
        assert_eq!(
            pages::setup_label(
                overglot_settings::SetupItem::CapturePermission,
                Language::Russian
            ),
            "Разрешение на захват"
        );
    }

    #[test]
    fn interface_language_labels_cover_both_languages() {
        assert_eq!(
            interface_language_label(Language::Russian, UiLanguage::System),
            "Системный"
        );
        assert_eq!(
            interface_language_label(Language::English, UiLanguage::English),
            "English"
        );
        assert_eq!(
            interface_language_label(Language::Russian, UiLanguage::Russian),
            "Русский"
        );
    }

    #[test]
    fn selecting_an_interface_language_updates_the_draft_and_resolution() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overglot").join("config.toml");
        let controller = SettingsController::load(path);
        let mut draft = SettingsDraft::new(controller.config());
        let mut language = Language::Russian;

        select_interface_language(&mut draft, &mut language, UiLanguage::English);
        assert_eq!(language, Language::English);
        assert_eq!(draft.config().ui.language, UiLanguage::English);
        assert!(draft.is_dirty());

        select_interface_language(&mut draft, &mut language, UiLanguage::English);
        assert_eq!(language, Language::English);
    }

    #[test]
    fn settings_pages_include_setup_only_while_incomplete() {
        let incomplete = available_pages(true);
        assert_eq!(incomplete.first(), Some(&SettingsPage::Setup));
        assert_eq!(incomplete.len(), 7);
        assert!(incomplete.contains(&SettingsPage::Profiles));

        let complete = available_pages(false);
        assert!(!complete.contains(&SettingsPage::Setup));
        assert_eq!(complete.len(), 6);
        assert!(complete.contains(&SettingsPage::Profiles));
    }

    #[test]
    fn default_page_is_setup_while_incomplete() {
        assert_eq!(initial_page(true), SettingsPage::Setup);
        assert_eq!(initial_page(false), SettingsPage::Overview);
    }

    #[test]
    fn navigation_groups_cover_every_page_once() {
        let mut pages = Vec::new();
        for group in NavGroup::ALL {
            pages.extend_from_slice(group.pages());
        }
        assert_eq!(pages.len(), 6);
        assert!(!pages.contains(&SettingsPage::Setup));
        for page in [
            SettingsPage::Overview,
            SettingsPage::Profiles,
            SettingsPage::Overlay,
            SettingsPage::Translation,
            SettingsPage::Capture,
            SettingsPage::Advanced,
        ] {
            assert_eq!(
                pages.iter().filter(|candidate| **candidate == page).count(),
                1,
                "{page:?}"
            );
        }
    }

    #[test]
    fn runtime_labels_are_compact_and_localized() {
        let (headline, detail, color) = runtime_headline(Language::English, false, "capturing");
        assert_eq!(headline, "Translation is running");
        assert_eq!(detail, "Capture and translation are active");
        assert_eq!(color, theme::SUCCESS);
        assert_eq!(
            runtime_compact(Language::English, false, "capturing").0,
            "Running"
        );
        assert_eq!(runtime_compact(Language::Russian, true, "idle").0, "Пауза");
        assert_eq!(
            runtime_compact(Language::English, false, "runtime-unavailable").0,
            "overglot is not running"
        );
        assert_eq!(
            runtime_headline(Language::English, false, "error:boom").2,
            theme::ERROR
        );
    }

    #[test]
    fn units_are_localized_with_the_expected_spacing() {
        assert_eq!(Key::UnitMs.text(Language::Russian), " мс");
        assert_eq!(Key::UnitMs.text(Language::English), " ms");
        assert_eq!(Key::UnitFps.text(Language::Russian), " к/с");
        assert_eq!(Key::UnitFps.text(Language::English), " fps");
    }

    #[test]
    fn invalid_fields_map_to_their_pages() {
        assert_eq!(
            page_for_field("overlay.style.font_size"),
            Some(SettingsPage::Overlay)
        );
        assert_eq!(
            page_for_field("target_language"),
            Some(SettingsPage::Translation)
        );
        assert_eq!(page_for_field("capture.fps"), Some(SettingsPage::Capture));
        assert_eq!(
            page_for_field("dialogue.advance_mode"),
            Some(SettingsPage::Overlay)
        );
        assert_eq!(
            page_for_field("dialogue.text_reveal"),
            Some(SettingsPage::Overlay)
        );
        assert_eq!(
            page_for_field("pipeline.settle_ms"),
            Some(SettingsPage::Advanced)
        );
        assert_eq!(
            page_for_field("pipeline.filter_patterns"),
            Some(SettingsPage::Advanced)
        );
        assert_eq!(page_for_field("ocr.threads"), Some(SettingsPage::Advanced));
        assert_eq!(
            page_for_field("setup.languages_confirmed"),
            Some(SettingsPage::Setup)
        );
        assert_eq!(page_for_field("profile.name"), Some(SettingsPage::Profiles));
        assert_eq!(
            page_for_field("profile.active"),
            Some(SettingsPage::Profiles)
        );
        assert_eq!(
            page_for_field("dialogue.static_content_idle"),
            Some(SettingsPage::Profiles)
        );
        assert_eq!(
            page_for_field("pipeline.idle_enter_threshold"),
            Some(SettingsPage::Advanced)
        );
        assert_eq!(
            page_for_field("translation.ollama.host"),
            Some(SettingsPage::Translation)
        );
        assert_eq!(
            page_for_field("translation.ollama.model"),
            Some(SettingsPage::Translation)
        );
        assert_eq!(
            page_for_field("translation.deepl.api_key"),
            Some(SettingsPage::Translation)
        );
        assert_eq!(
            page_for_field("translation.engines"),
            Some(SettingsPage::Translation)
        );
        assert_eq!(page_for_field("version"), None);
    }

    #[test]
    fn ui_commands_map_to_control_commands() {
        assert_eq!(
            control_command(UiCommand::SettingsChanged),
            ControlCommand::SettingsChanged
        );
        assert_eq!(
            control_command(UiCommand::RequestCapture),
            ControlCommand::Capture
        );
        assert_eq!(control_command(UiCommand::Pause), ControlCommand::Pause);
        assert_eq!(control_command(UiCommand::Resume), ControlCommand::Resume);
        assert_eq!(
            control_command(UiCommand::PickRegion),
            ControlCommand::PickRegion
        );
        assert_eq!(
            control_command(UiCommand::PositionOverlay),
            ControlCommand::PositionOverlay
        );
        assert_eq!(control_command(UiCommand::Quit), ControlCommand::Quit);
    }

    #[test]
    fn enabling_ollama_without_a_model_shows_an_inline_error_on_the_translation_page() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overglot").join("config.toml");
        let mut controller = SettingsController::load(path);
        let mut draft = SettingsDraft::new(controller.config());

        draft.edit(|config| {
            config.translation.engines = overglot_settings::chain_enable(
                &config.translation.engines,
                overglot_core::EngineKind::Ollama,
            );
        });
        assert!(
            !draft.save(&mut controller),
            "an enabled engine must be configured"
        );
        let field = draft.last_error_field().expect("a validation error");
        assert_eq!(field, "translation.ollama.model");
        assert_eq!(
            page_for_field(field),
            Some(SettingsPage::Translation),
            "the error points at the engine panel"
        );

        // Filling the model makes the same draft save and apply.
        draft.edit(|config| config.translation.ollama.model = "qwen2.5:3b".into());
        assert!(draft.save(&mut controller));
        assert_eq!(
            controller.config().translation.engines,
            vec![
                overglot_core::EngineKind::OpenAi,
                overglot_core::EngineKind::Ollama
            ]
        );
    }

    #[test]
    fn engine_chain_edits_persist_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("overglot").join("config.toml");
        let mut controller = SettingsController::load(&config_path);
        let mut draft = SettingsDraft::new(controller.config());

        draft.edit(|config| {
            config.translation.engines = overglot_settings::chain_enable(
                &overglot_settings::chain_enable(
                    &config.translation.engines,
                    overglot_core::EngineKind::Deepl,
                ),
                overglot_core::EngineKind::Google,
            );
            config.translation.deepl.api_key = Some("key".into());
        });
        assert!(draft.save(&mut controller));

        // Reordering persists as configured.
        draft.edit(|config| {
            config.translation.engines = overglot_settings::chain_make_primary(
                &config.translation.engines,
                overglot_core::EngineKind::Google,
            );
        });
        assert!(draft.save(&mut controller));

        let reloaded = SettingsController::load(&config_path);
        assert_eq!(
            reloaded.config().translation.engines,
            vec![
                overglot_core::EngineKind::Google,
                overglot_core::EngineKind::OpenAi,
                overglot_core::EngineKind::Deepl
            ]
        );
        assert_eq!(
            reloaded.config().translation.primary(),
            overglot_core::EngineKind::Google
        );
    }

    #[test]
    fn filter_pattern_editor_buffer_roundtrips_and_ignores_blank_lines() {
        let patterns = vec![r"(?i)\bHUD\b".to_owned(), r"\d{4}".to_owned()];
        let text = filter_patterns_text(&patterns);
        assert_eq!(text, "(?i)\\bHUD\\b\n\\d{4}");
        assert_eq!(parse_filter_patterns(&text), patterns);

        assert_eq!(
            parse_filter_patterns("  \n  (?i)LC  \n\n\t\\d+ \n"),
            vec!["(?i)LC", "\\d+"]
        );
        assert!(parse_filter_patterns("\n \n\t").is_empty());
    }

    #[test]
    fn filter_editor_text_follows_the_active_profile() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overglot").join("config.toml");
        let mut controller = SettingsController::load(path);

        controller
            .update(|config| config.pipeline.filter_patterns = vec![r"\bA\b".into()])
            .unwrap();
        let default_text = filter_patterns_text(&controller.config().pipeline.filter_patterns);
        assert_eq!(default_text, r"\bA\b");

        let slug = controller.create_profile("Other game").unwrap();
        controller
            .update(|config| config.pipeline.filter_patterns = vec![r"\bB\b".into()])
            .unwrap();
        assert_eq!(
            filter_patterns_text(&controller.config().pipeline.filter_patterns),
            r"\bB\b"
        );

        controller.select_profile(DEFAULT_PROFILE_SLUG).unwrap();
        assert_eq!(
            filter_patterns_text(&controller.config().pipeline.filter_patterns),
            default_text
        );
        controller.select_profile(&slug).unwrap();
        assert_eq!(
            filter_patterns_text(&controller.config().pipeline.filter_patterns),
            r"\bB\b"
        );
    }

    #[test]
    fn invalid_filter_pattern_fails_to_save_and_points_at_advanced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overglot").join("config.toml");
        let mut controller = SettingsController::load(path);
        let mut draft = SettingsDraft::new(controller.config());

        draft.edit(|config| config.pipeline.filter_patterns = vec!["(unclosed".into()]);
        assert!(!draft.save(&mut controller));
        let field = draft.last_error_field().expect("a validation error");
        assert_eq!(field, "pipeline.filter_patterns");
        assert_eq!(
            page_for_field(field),
            Some(SettingsPage::Advanced),
            "the error points at the filter editor"
        );
        assert!(
            controller.config().pipeline.filter_patterns.is_empty(),
            "the persisted list stays unchanged"
        );
        assert_eq!(
            draft.config().pipeline.filter_patterns,
            vec!["(unclosed"],
            "the invalid edit stays in the draft for the editor"
        );

        draft.edit(|config| config.pipeline.filter_patterns = vec![r"(?i)\bHUD\b".into()]);
        assert!(draft.save(&mut controller));
        assert_eq!(
            controller.config().pipeline.filter_patterns,
            vec![r"(?i)\bHUD\b"]
        );
    }

    #[test]
    fn save_state_reports_saved_saving_and_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overglot").join("config.toml");
        let mut controller = SettingsController::load(path);
        let mut draft = SettingsDraft::new(controller.config());

        assert_eq!(save_state(&draft), SaveState::Saved);

        draft.edit(|config| config.overlay.style.font_size = 32.0);
        assert_eq!(save_state(&draft), SaveState::Saving);

        draft.edit(|config| config.general.target_language.clear());
        assert!(!draft.save(&mut controller));
        assert!(matches!(save_state(&draft), SaveState::Error(_)));
    }
}
