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
    self, Align, Button, Color32, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Sense,
    Stroke, Vec2,
};
use overglot_bergamot::{
    BergamotModelError, BergamotModels, EngineCatalog, HttpDownloader as BergamotDownloader,
    current_platform, engine_dir, install_engine, resolve_engine,
};
use overglot_core::{EngineKind, OutputInfo, OverlayPosition};
use overglot_ocr::models::{HttpDownloader, ModelError, ModelManager, ModelManifest};
use overglot_overlay::{
    output::query_outputs,
    picker::{PickerOutcome, PickerSession},
    positioner::{PositionOutcome, PositionSession},
};
use overglot_settings::{
    CAPTURE_IO_TIMEOUT, CaptureReply, ControlClient, ControlCommand, ControlError, ControlReply,
    SettingsController, SettingsDraft, SetupFacts,
};

use crate::{
    bergamot_ui::{BergamotUi, EngineUi, plan_rows},
    kwin::KwinCaptureExclusion,
    models::ModelUi,
    overlay_positioner::sample_panel,
    region_picker::{PickerUiState, SharedPickerUiState, picker_request, resolve_picker_output},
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

fn capture_feedback(reply: &CaptureReply) -> String {
    match reply {
        CaptureReply::Started => "Запускаю захват; ожидаю системный диалог…".into(),
        CaptureReply::StartedWithToken => "Восстанавливаю сохранённое разрешение…".into(),
        CaptureReply::AlreadyActive => "Захват уже идёт на текущем мониторе".into(),
        CaptureReply::Error(error) => format!("Не удалось запустить захват: {error}"),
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
            runtime_status,
            "Capturing" | "Translating" | "Showing translation"
        )
}

fn needs_grant_renewal(granted: bool, runtime_status: &str) -> bool {
    !granted
        && runtime_status
            .to_ascii_lowercase()
            .contains("grant capture again")
}

fn capture_permission_state(granted: bool, renewal: bool) -> (&'static str, &'static str) {
    if granted {
        (
            "Разрешение получено",
            "Захват разрешён для выбранного монитора.",
        )
    } else if renewal {
        (
            "Нужно новое разрешение",
            "Монитор изменён. Нажмите «Запросить захват», чтобы выбрать его в системном диалоге заново.",
        )
    } else {
        (
            "Разрешение не получено",
            "Нажмите «Запросить захват» и выберите монитор с игрой в системном диалоге.",
        )
    }
}

/// The persistent UI badge. Active capture/translation phases are deliberately
/// omitted: the pipeline cycles through them every few seconds, and showing
/// every transient phase makes the toolbar and Overview flicker.
fn runtime_badge(paused: bool, runtime_status: &str) -> Option<(String, Color32)> {
    let trimmed = runtime_status.trim();
    let normalized = trimmed.to_ascii_lowercase();
    if normalized.starts_with("error") {
        return Some((trimmed.to_owned(), theme::ERROR));
    }
    if paused {
        return Some(("Пауза".into(), theme::WARNING));
    }
    match normalized.as_str() {
        "" | "idle" => Some(("Ожидание".into(), theme::MUTED)),
        "starting capture" => Some(("Запуск захвата".into(), theme::WARNING)),
        _ => None,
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
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Overview => "Обзор",
            Self::Profiles => "Профили",
            Self::Overlay => "Оверлей",
            Self::Translation => "Перевод",
            Self::Capture => "Захват",
            Self::Advanced => "Дополнительно",
            Self::Setup => "Настройка",
        }
    }

    pub(crate) fn subtitle(self) -> &'static str {
        match self {
            Self::Overview => "Состояние приложения и быстрые действия",
            Self::Profiles => "Игровые профили и переключение",
            Self::Overlay => "Внешний вид и поведение панели перевода",
            Self::Translation => "Языки, контекст, движки перевода и их порядок",
            Self::Capture => "Монитор, регион субтитров и OCR-модели",
            Self::Advanced => "Технические настройки и диагностика",
            Self::Setup => "Шаги, которые нужно пройти до запуска перевода",
        }
    }
}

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

fn settings_viewport() -> egui::ViewportBuilder {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/overglot.png"))
        .expect("embedded settings icon is a valid PNG");
    egui::ViewportBuilder::default()
        .with_inner_size(theme::DEFAULT_WINDOW_SIZE)
        .with_min_inner_size(theme::MIN_WINDOW_SIZE)
        .with_title("Overglot settings")
        .with_app_id("overglot")
        .with_icon(icon)
}

/// Opens the settings window on the calling thread. The runtime must keep the
/// capture session and pipeline on their own threads; the UI observes picker
/// status and sends commands through a channel.
pub fn run_settings(
    controller: SettingsController,
    handles: SettingsHandles,
) -> eframe::Result<()> {
    let mut options = eframe::NativeOptions {
        viewport: settings_viewport(),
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
    deepl_key_input: String,
    /// Whether the target-language picker shows the custom-code field.
    target_language_custom: bool,
    /// Which engine's settings panel is shown on the Translation page.
    translation_panel: EngineKind,
    /// The last Ollama reachability result from the manual probe.
    ollama_probe: Option<Result<(), String>>,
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
        let filter_patterns_input =
            filter_patterns_text(&controller.config().pipeline.filter_patterns);
        let mut app = Self {
            draft: SettingsDraft::new(controller.config()),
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
            deepl_key_input: String::new(),
            target_language_custom: false,
            translation_panel: EngineKind::OpenAi,
            ollama_probe: None,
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
        self.status = Some("Отправляю запрос захвата…".into());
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
                self.status = Some(capture_feedback(&reply));
                self.capture_events = None;
            }
            Ok(Ok(ControlReply::Error(error))) => {
                self.status = Some(format!("Не удалось запустить захват: {error}"));
                self.capture_events = None;
            }
            Ok(Ok(ControlReply::Status(status))) => {
                self.status = Some(status);
                self.capture_events = None;
            }
            Ok(Ok(ControlReply::Ok)) => {
                self.status = Some("Запрос захвата отправлен".into());
                self.capture_events = None;
            }
            Ok(Err(error)) => {
                self.status = Some(format!("Не удалось связаться с Overglot: {error}"));
                self.capture_events = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.status = Some("Не удалось получить ответ от Overglot".into());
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
                self.status = Some("Модель Bergamot готова".into());
            }
            return;
        }
        if disconnected && self.bergamot.is_busy() {
            self.bergamot_events = None;
            self.bergamot
                .set_error("процесс загрузки моделей Bergamot неожиданно завершился");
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
                self.status = Some("Движок Bergamot установлен".into());
            }
            return;
        }
        if disconnected && self.engine.is_busy() {
            self.engine_events = None;
            self.engine
                .set_error("процесс загрузки движка Bergamot неожиданно завершился");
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
                self.status = Some("OCR-модели готовы".into());
            }
            return;
        }
        if disconnected && self.model.is_busy() {
            self.model_events = None;
            self.model
                .set_error("процесс загрузки моделей неожиданно завершился");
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
                .or_else(|| Some("Выделите область субтитров на игровом экране".into()));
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
                        match self.controller.set_region(region) {
                            Ok(()) => {
                                self.draft.apply_saved_region(region);
                                self.picker_message = Some("Область субтитров сохранена".into());
                                self.status = Some("Область субтитров сохранена".into());
                                let _ = self.send(UiCommand::SettingsChanged);
                            }
                            Err(error) => {
                                self.picker_message =
                                    Some(format!("Не удалось сохранить область: {error}"));
                            }
                        }
                    }
                    Ok(PickerOutcome::Cancelled) => {
                        self.picker_message = Some("Выбор области отменён".into());
                        self.status = Some("Область не изменена".into());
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
                .apply_saved_region(self.controller.config().region);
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
            self.picker_message =
                Some("Исправьте некорректные настройки перед выбором области".into());
            return;
        }
        if was_dirty {
            let _ = self.send(UiCommand::SettingsChanged);
        }
        if self.runtime_picker {
            let _ = self.send(UiCommand::PickRegion);
            self.picker_message = Some("Открываю выбор области на игровом экране…".into());
            return;
        }

        let outputs = match query_outputs() {
            Ok(outputs) => outputs,
            Err(error) => {
                self.picker_message = Some(format!("Выбор области на экране недоступен: {error}"));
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
        )
        .and_then(PickerSession::start)
        {
            Ok(session) => {
                self.standalone_picker = Some(session);
                self.picker_message = Some("Выделите область субтитров на игровом экране".into());
            }
            Err(error) => {
                self.picker_message = Some(error.to_string());
            }
        }
    }

    fn begin_position_selection(&mut self) {
        if self.standalone_positioner.is_some() || self.positioner_baseline.is_some() {
            self.positioner_message = Some("Позиционирование уже открыто".into());
            return;
        }
        let was_dirty = self.draft.is_dirty();
        if !self.draft.save(&mut self.controller) {
            self.positioner_message =
                Some("Исправьте некорректные настройки перед позиционированием".into());
            return;
        }
        if was_dirty {
            let _ = self.send(UiCommand::SettingsChanged);
        }

        if self.controls_enabled {
            if self.position_events.is_some() {
                self.positioner_message = Some("Открываю позиционирование…".into());
                return;
            }
            self.position_events = Some(self.commands.send_position_async());
            self.positioner_message = Some("Открываю позиционирование…".into());
            return;
        }

        let config = self.draft.config().clone();
        let outputs = match query_outputs() {
            Ok(outputs) => outputs,
            Err(error) => {
                self.positioner_message =
                    Some(format!("Позиционирование на экране недоступно: {error}"));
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
                self.positioner_message =
                    Some(format!("Не удалось определить область субтитров: {error}"));
                return;
            }
        };
        if self.positioner_kwin.is_none() {
            match KwinCaptureExclusion::start() {
                Ok(bridge) => self.positioner_kwin = Some(bridge),
                Err(error) => {
                    self.positioner_message = Some(format!(
                        "Для позиционирования поверх субтитров нужен KWin capture exclusion: {error}"
                    ));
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
                self.positioner_message = Some("Перетащите панель на игровом экране".into());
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
                self.positioner_message = Some("Позиционирование на игровом экране…".into());
                ctx.request_repaint();
            }
            Ok(Ok(ControlReply::Error(error))) => {
                self.position_events = None;
                self.positioner_message =
                    Some(format!("Не удалось открыть позиционирование: {error}"));
            }
            Ok(Ok(other)) => {
                self.position_events = None;
                self.positioner_message = Some(format!("Неожиданный ответ: {other:?}"));
            }
            Ok(Err(error)) => {
                self.position_events = None;
                self.positioner_message = Some(format!("Не удалось связаться с Overglot: {error}"));
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            Err(TryRecvError::Disconnected) => {
                self.position_events = None;
                self.positioner_message = Some("Не удалось получить ответ от Overglot".into());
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
                                self.positioner_message = Some("Позиция оверлея сохранена".into());
                                self.status = Some("Позиция оверлея сохранена".into());
                                let _ = self.send(UiCommand::SettingsChanged);
                            }
                            Err(error) => {
                                self.positioner_message =
                                    Some(format!("Не удалось сохранить позицию: {error}"));
                            }
                        }
                    }
                    Ok(PositionOutcome::Cancelled) => {
                        self.positioner_message = Some("Позиционирование отменено".into());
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
            self.positioner_message = Some("Позиционирование не завершено".into());
            ctx.request_repaint();
            return;
        }
        self.controller.reload();
        let current = self.controller.config().overlay.position;
        if current != baseline {
            self.draft.apply_saved_position(current);
            self.positioner_baseline = None;
            self.positioner_wait_started = None;
            self.positioner_message = Some("Позиция оверлея сохранена".into());
            self.status = Some("Позиция оверлея сохранена".into());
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
            self.status = Some("Языковая пара подтверждена".into());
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
        if matches!(
            runtime.trim(),
            "Capturing" | "Translating" | "Showing translation"
        ) && self
            .status
            .as_deref()
            .is_some_and(|status| status.starts_with("Запускаю") || status.starts_with("Ожидаю"))
        {
            self.status = None;
        }
        if self.controller.active_profile_slug() != self.draft.profile_slug() {
            if self.draft.is_dirty() {
                self.profile_error = Some(
                    "Активный профиль изменён извне. Сохраните настройки или перезагрузите окно."
                        .into(),
                );
            } else {
                self.draft = SettingsDraft::new(self.controller.config());
                self.filter_patterns_input =
                    filter_patterns_text(&self.draft.config().pipeline.filter_patterns);
                self.target_language_custom = false;
                self.profile_rename_input = self.controller.active_profile_name().to_owned();
                self.status = Some("Активный профиль изменён".into());
            }
        }
    }

    fn status_badge(&self) -> Option<(String, Color32)> {
        runtime_badge(
            self.paused.load(Ordering::SeqCst),
            &self.runtime_status_text(),
        )
    }

    fn page_header(&mut self, ui: &mut egui::Ui, title: &str, subtitle: &str) {
        let state = self.save_state();
        let status = self.status.clone();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                theme::page_header(ui, title, subtitle);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let profile = self.controller.active_profile_name().to_owned();
                if !profile.is_empty() {
                    theme::status_chip(ui, &format!("Профиль: {profile}"), theme::ACCENT);
                }
                match &state {
                    SaveState::Saved => theme::status_chip(ui, "Сохранено", theme::SUCCESS),
                    SaveState::Saving => theme::status_chip(ui, "Сохранение…", theme::WARNING),
                    SaveState::Error(_) => theme::status_chip(ui, "Ошибка", theme::ERROR),
                }
                if let Some(status) = status {
                    ui.label(RichText::new(status).small().color(theme::MUTED));
                }
            });
        });
        ui.add_space(12.0);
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
                        ui.add(egui::Label::new(RichText::new(&error).color(theme::ERROR)).wrap());
                        if let Some(target) = target
                            && target != self.page
                            && ui.button("Открыть раздел").clicked()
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
        if runtime.starts_with("Error") {
            theme::banner(ui, &runtime, theme::ERROR);
            return true;
        }
        if !self.controller.warnings().is_empty() {
            let text = format!(
                "В конфигурации есть предупреждения: {}",
                self.controller.warnings().len()
            );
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
            ui.label(RichText::new(message).small().color(theme::ERROR));
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some((label, color)) = self.status_badge() {
                theme::status_chip(ui, &label, color);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button(RichText::new("Ещё").color(theme::MUTED), |ui| {
                    if ui.button("Открыть папку конфига").clicked() {
                        if let Some(dir) = self.controller.path().parent() {
                            let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
                        }
                        ui.close();
                    }
                    if ui.button("Выход").clicked() {
                        let _ = self.send(UiCommand::Quit);
                        ui.close();
                    }
                });
                let paused = self.paused.load(Ordering::SeqCst);
                let enabled = self.controls_enabled;
                ui.add_enabled_ui(enabled, |ui| {
                    if theme::secondary_button(
                        ui,
                        if paused {
                            "Продолжить"
                        } else {
                            "Пауза"
                        },
                    )
                    .clicked()
                    {
                        let _ = self.send(if paused {
                            UiCommand::Resume
                        } else {
                            UiCommand::Pause
                        });
                    }
                });
            });
        });
        let rect = ui.max_rect();
        ui.painter().hline(
            rect.x_range(),
            rect.bottom() + 8.0,
            Stroke::new(1.0, theme::BORDER),
        );
    }

    fn navigation(&mut self, ui: &mut egui::Ui) {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                self.app_mark(ui);
                ui.add_space(8.0);
                ui.label(RichText::new("Overglot").strong().color(theme::TEXT));
            });
            ui.add_space(20.0);
            for page in available_pages(self.setup_incomplete()) {
                let selected = self.page == page;
                let response = ui.add_sized(
                    [ui.available_width(), 38.0],
                    Button::new(RichText::new(page.label()).color(if selected {
                        theme::TEXT
                    } else {
                        theme::MUTED
                    }))
                    .fill(if selected {
                        Color32::from_rgb(0x22, 0x2B, 0x3A)
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(6)),
                );
                if selected {
                    let rect = response.rect;
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(
                            rect.left_top() + Vec2::new(0.0, 7.0),
                            Vec2::new(3.0, rect.height() - 14.0),
                        ),
                        CornerRadius::same(2),
                        theme::ACCENT,
                    );
                }
                if response.clicked() {
                    self.page = page;
                    self.status = None;
                }
            }
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.label(
                    RichText::new(format!("v{}", overglot_core::VERSION))
                        .small()
                        .color(theme::MUTED),
                );
                if self.setup_incomplete() {
                    ui.label(
                        RichText::new("Настройка не завершена")
                            .small()
                            .color(theme::WARNING),
                    );
                }
            });
        });
    }

    fn app_mark(&self, ui: &mut egui::Ui) {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(8), theme::SURFACE);
        let left = rect.left() + 7.0;
        let right = rect.right() - 7.0;
        painter.line_segment(
            [
                egui::pos2(left, rect.top() + 9.0),
                egui::pos2(right, rect.top() + 9.0),
            ],
            Stroke::new(2.0, theme::TEXT),
        );
        painter.line_segment(
            [
                egui::pos2(left, rect.top() + 15.0),
                egui::pos2(left + 12.0, rect.top() + 15.0),
            ],
            Stroke::new(2.0, theme::TEXT),
        );
        painter.line_segment(
            [
                egui::pos2(left, rect.top() + 21.0),
                egui::pos2(right - 2.0, rect.top() + 21.0),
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
        self.page_header(ui, page.label(), page.subtitle());
        if self.global_banner(ui) {
            ui.add_space(8.0);
        }
        match page {
            SettingsPage::Overlay => self.overlay_page(ui),
            _ => {
                ScrollArea::vertical()
                    .id_salt(page.label())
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
                self.status = Some("Исправьте некорректные настройки перед закрытием".into());
            }
        }

        egui::Panel::top("toolbar")
            .frame(
                Frame::new()
                    .fill(theme::BG)
                    .inner_margin(Margin::symmetric(20, 10)),
            )
            .show(ui, |ui| self.toolbar(ui));
        egui::Panel::left("navigation")
            .exact_size(theme::SIDEBAR_WIDTH)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(theme::SIDEBAR)
                    .inner_margin(Margin::symmetric(12, 16)),
            )
            .show(ui, |ui| {
                self.navigation(ui);
                let rect = ui.max_rect();
                ui.painter().vline(
                    rect.right() + 12.0,
                    rect.y_range(),
                    Stroke::new(1.0, theme::BORDER),
                );
            });
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::BG)
                    .inner_margin(Margin::symmetric(theme::PAGE_PADDING as i8, 12)),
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
        } else if self.controls_enabled {
            // The status and grant pollers update shared state from another
            // thread; keep the window refreshing even without pointer input.
            ctx.request_repaint_after(Duration::from_millis(500));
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
        assert!(grant_state(true, "Idle"));
        assert!(grant_state(false, "Capturing"));
        assert!(grant_state(false, "Translating"));
        assert!(grant_state(false, "Showing translation"));
        assert!(!grant_state(false, "Starting capture"));
        assert!(!grant_state(false, "Error: no"));
        assert!(grant_state(true, "Error: no"));
    }

    #[test]
    fn renewal_state_requires_a_missing_grant_and_an_explicit_runtime_error() {
        assert!(!needs_grant_renewal(true, "Capturing"));
        assert!(!needs_grant_renewal(false, "Idle"));
        assert!(needs_grant_renewal(
            false,
            "Error: Game monitor changed: grant capture again"
        ));
        assert!(!needs_grant_renewal(false, "Starting capture"));
    }

    #[test]
    fn capture_permission_copy_distinguishes_missing_and_renewal() {
        assert_eq!(
            capture_permission_state(false, true).0,
            "Нужно новое разрешение"
        );
        assert_eq!(
            capture_permission_state(false, false).0,
            "Разрешение не получено"
        );
        assert_eq!(
            capture_permission_state(true, false).0,
            "Разрешение получено"
        );
        assert!(capture_permission_state(false, true).1.contains("заново"));
    }

    #[test]
    fn capture_feedback_reports_the_runtime_outcome() {
        assert!(capture_feedback(&CaptureReply::Started).contains("системный диалог"));
        assert!(capture_feedback(&CaptureReply::StartedWithToken).contains("Восстанавливаю"));
        assert!(capture_feedback(&CaptureReply::AlreadyActive).contains("уже идёт"));
        assert!(capture_feedback(&CaptureReply::Error("denied".into())).contains("denied"));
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
            runtime_badge(false, "Starting capture"),
            Some(("Запуск захвата".into(), theme::WARNING))
        );
        assert_eq!(runtime_badge(false, "Capturing"), None);
        assert_eq!(runtime_badge(false, "Translating"), None);
        assert_eq!(runtime_badge(false, "Showing translation"), None);
        assert_eq!(
            runtime_badge(false, "Idle"),
            Some(("Ожидание".into(), theme::MUTED))
        );
        assert_eq!(
            runtime_badge(true, "Capturing"),
            Some(("Пауза".into(), theme::WARNING))
        );
        assert_eq!(
            runtime_badge(false, "Error: boom"),
            Some(("Error: boom".into(), theme::ERROR))
        );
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
        let viewport = settings_viewport();
        assert_eq!(viewport.app_id.as_deref(), Some("overglot"));
        assert!(viewport.icon.is_some());
        assert_eq!(viewport.title.as_deref(), Some("Overglot settings"));
        assert_eq!(
            viewport.inner_size.map(|size| [size.x, size.y]),
            Some(theme::DEFAULT_WINDOW_SIZE)
        );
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
