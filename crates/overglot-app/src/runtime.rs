use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use overglot_capture::{
    crop::crop_region,
    mapping::{GeometryMapping, calibrate, validate_configured_output},
    portal::PortalBackend,
};
use overglot_core::{
    CaptureBackend, CaptureError, CaptureInfo, CaptureRequest, FrameSource, OcrError,
    OverlayBackend, OverlayEvent, OverlayHandle, OverlayRequest, PanelContent, RedactionRegistry,
};
use overglot_ocr::{
    engine::{PpOcrV6Config, PpOcrV6Engine},
    models::{ModelManager, ModelManifest, default_models_root},
};
use overglot_overlay::{
    backend::LayerShellOverlayBackend,
    output::query_outputs,
    picker::{PickerOutcome, PickerSession},
};
use overglot_settings::{
    ControlCommand, ControlError, ControlReply, ControlServer, ProviderPreset, SettingsController,
    SetupFacts, default_translation_cache_path, resolve_credential,
};
use overglot_translation::{
    cache::{DEFAULT_HOT_CAPACITY, PersistentCacheConfig, TranslationCache},
    client::{OpenAiClient, OpenAiClientConfig, OpenAiPreset},
    prompt::PromptBuilder,
    translator::OpenAiTranslator,
};
use tracing::{debug, error, info, warn};

use crate::{
    ocr_service::{OcrEvent, OcrService},
    pipeline::state::{Pipeline, PipelineAction, PipelineConfig, PipelineEvent},
    region_picker::{
        ActivePicker, PickerUiState, SharedPickerUiState, mark_picker_active, mark_picker_finished,
        new_picker_state, picker_request,
    },
    translation_service::{TranslationEvent, TranslationService},
    tray::{TrayAction, TrayHandle, TrayStatus},
};

enum RuntimeCommand {
    Tray(TrayAction),
    Control(ControlCommand),
    /// A control command whose caller waits for the result of applying it.
    ControlSync(ControlCommand, SyncSender<ControlReply>),
    CaptureStarted {
        generation: u64,
        result: Result<StartedCapture, CaptureError>,
    },
    OcrLoaded(Result<OcrService, OcrError>),
    TranslationLoaded(Box<Result<TranslationService, String>>),
}

struct StartedCapture {
    // The backend owns the weak handle used by `stop`. Dropping it would stop
    // the session right after start, so it travels with the frame source for
    // as long as capture runs.
    backend: Box<dyn CaptureBackend>,
    info: CaptureInfo,
    source: Box<dyn FrameSource>,
    mapping: Option<GeometryMapping>,
    calibration: Option<String>,
    requested_output: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CapturePlan {
    Starting,
    AlreadyActive,
    StartWithToken,
    StartFresh,
}

fn capture_plan(
    configured_output: Option<&str>,
    active_output: Option<&str>,
    capture_starting: bool,
    capture_present: bool,
    has_token: bool,
) -> CapturePlan {
    if capture_starting {
        return CapturePlan::Starting;
    }
    if capture_present {
        return if configured_output.is_none() || configured_output == active_output {
            CapturePlan::AlreadyActive
        } else {
            CapturePlan::StartFresh
        };
    }
    if has_token {
        CapturePlan::StartWithToken
    } else {
        CapturePlan::StartFresh
    }
}

fn build_capture_request(
    fps: u8,
    region: overglot_core::Region,
    output: Option<&str>,
    token: Option<&str>,
) -> Result<CaptureRequest, CaptureError> {
    let mut request = CaptureRequest::new(fps, region)?;
    if let Some(output) = output {
        request = request.with_output(output);
    }
    if let Some(token) = token {
        request = request.with_restore_token(token);
    }
    Ok(request)
}

fn capture_target_changed(
    previous_output: Option<&str>,
    next_output: Option<&str>,
    active_output: Option<&str>,
) -> bool {
    let Some(next) = next_output else {
        return false;
    };
    !(previous_output == Some(next) || active_output == Some(next))
}

fn token_target_mismatch(configured_output: Option<&str>, last_captured: Option<&str>) -> bool {
    matches!(
        (configured_output, last_captured),
        (Some(configured), Some(captured)) if configured != captured
    )
}

pub struct Runtime {
    commands: Sender<RuntimeCommand>,
    command_rx: Receiver<RuntimeCommand>,
    controller: SettingsController,
    redactions: RedactionRegistry,
    manager: Option<ModelManager>,
    capture_granted: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    settings_child: Option<Child>,
    status_text: Arc<Mutex<String>>,
    tray: Option<TrayHandle>,
    overlay_backend: Box<dyn OverlayBackend>,
    overlay: Option<Box<dyn OverlayHandle>>,
    picker: Option<Box<dyn ActivePicker>>,
    picker_state: SharedPickerUiState,
    latest_panel: Option<PanelContent>,
    capture_backend: Option<Box<dyn CaptureBackend>>,
    capture: Option<Box<dyn FrameSource>>,
    capture_info: Option<CaptureInfo>,
    capture_output: Option<String>,
    last_capture_output: Option<String>,
    mapping: Option<GeometryMapping>,
    capture_starting: bool,
    capture_generation: u64,
    capture_failed: bool,
    capture_used_token: bool,
    capture_frames_seen: u64,
    calibration_error: Option<String>,
    ocr: Option<OcrService>,
    ocr_loading: bool,
    ocr_failed: bool,
    ocr_warmed: bool,
    translation: Option<TranslationService>,
    translation_loading: bool,
    translation_failed: bool,
    pipeline: Option<Pipeline>,
    pipeline_active: bool,
    models_ready: bool,
    status: TrayStatus,
    last_tray_status: Option<TrayStatus>,
    started_at: Instant,
    last_setup_check: Instant,
    last_diagnostics_log: Instant,
    quit: bool,
    control_shutdown: Arc<AtomicBool>,
    control_thread: Option<JoinHandle<()>>,
}

impl Runtime {
    pub fn new(controller: SettingsController, redactions: RedactionRegistry) -> Self {
        let (commands, command_rx) = mpsc::channel();
        let manager = match ModelManifest::bundled() {
            Ok(manifest) => Some(ModelManager::new(default_models_root(), manifest)),
            Err(error) => {
                error!("OCR model manifest is invalid: {error}");
                None
            }
        };
        let models_ready = manager
            .as_ref()
            .is_some_and(|manager| manager.verify().is_ok());
        let capture_granted = Arc::new(AtomicBool::new(
            controller.config().capture.restore_token.is_some(),
        ));
        if let Some(credential) =
            resolve_credential(controller.config().translation.openai.api_key.as_ref())
        {
            redactions.add_secret(credential.secret());
        }
        if let Some(token) = &controller.config().capture.restore_token {
            redactions.add_secret(token);
        }
        Self {
            commands,
            command_rx,
            controller,
            redactions,
            manager,
            capture_granted,
            paused: Arc::new(AtomicBool::new(false)),
            settings_child: None,
            status_text: Arc::new(Mutex::new("idle".into())),
            tray: None,
            overlay_backend: Box::new(LayerShellOverlayBackend::new()),
            overlay: None,
            picker: None,
            picker_state: new_picker_state(),
            latest_panel: None,
            capture_backend: None,
            capture: None,
            capture_info: None,
            capture_output: None,
            last_capture_output: None,
            mapping: None,
            capture_starting: false,
            capture_generation: 0,
            capture_failed: false,
            capture_used_token: false,
            capture_frames_seen: 0,
            calibration_error: None,
            ocr: None,
            ocr_loading: false,
            ocr_failed: false,
            ocr_warmed: false,
            translation: None,
            translation_loading: false,
            translation_failed: false,
            pipeline: None,
            pipeline_active: false,
            models_ready,
            status: TrayStatus::Idle,
            last_tray_status: None,
            started_at: Instant::now(),
            last_setup_check: Instant::now(),
            last_diagnostics_log: Instant::now(),
            quit: false,
            control_shutdown: Arc::new(AtomicBool::new(false)),
            control_thread: None,
        }
    }

    pub fn run(mut self, server: ControlServer) -> Result<(), Box<dyn std::error::Error>> {
        self.spawn_control(server);
        self.spawn_tray();
        self.ensure_ready();
        // After setup, a stored restore token lets the app start capturing
        // without opening a dialog. During setup the user starts it explicitly
        // from the settings window.
        if self.controller.config().setup.region_confirmed
            && self.controller.config().capture.restore_token.is_some()
        {
            self.start_capture();
        }
        if !self.setup_facts().is_complete() && std::env::var_os("OVERGLOT_NO_SETTINGS").is_none() {
            self.open_settings();
        }
        info!("overglot runtime started");

        while !self.quit {
            match self.command_rx.recv_timeout(Duration::from_millis(20)) {
                Ok(command) => self.handle_command(command),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.poll_services();
            self.poll_capture();
            self.poll_picker();
            self.tick();
            self.periodic_setup();
            self.publish_status();
        }

        self.shutdown();
        Ok(())
    }

    fn now_ms(&self) -> u64 {
        self.started_at.elapsed().as_millis() as u64
    }

    fn handle_pipeline(&mut self, event: PipelineEvent) {
        let Some(mut pipeline) = self.pipeline.take() else {
            return;
        };
        let actions = pipeline.handle(event);
        self.apply_actions(actions);
        self.pipeline = Some(pipeline);
    }

    fn handle_command(&mut self, command: RuntimeCommand) {
        match command {
            RuntimeCommand::Tray(action) => self.handle_tray(action),
            RuntimeCommand::Control(command) => self.handle_control(command),
            RuntimeCommand::ControlSync(command, reply) => {
                let result = self.handle_control_sync(command);
                let _ = reply.send(result);
            }
            RuntimeCommand::CaptureStarted { generation, result } => {
                self.on_capture_started(generation, result)
            }
            RuntimeCommand::OcrLoaded(result) => self.on_ocr_loaded(result),
            RuntimeCommand::TranslationLoaded(result) => self.on_translation_loaded(*result),
        }
    }

    fn handle_tray(&mut self, action: TrayAction) {
        match action {
            TrayAction::OpenSettings => self.open_settings(),
            TrayAction::Pause => self.pause(),
            TrayAction::Resume => self.resume(),
            TrayAction::PickRegion => self.start_picker(),
            TrayAction::SelectProfile(name) => {
                if let Err(error) = self.apply_profile(&name) {
                    self.set_error(format!("could not switch profile: {error}"));
                }
            }
            TrayAction::Quit => self.quit = true,
        }
    }

    fn handle_control(&mut self, command: ControlCommand) {
        match command {
            ControlCommand::OpenSettings => self.open_settings(),
            ControlCommand::SettingsChanged => self.on_settings_changed(),
            ControlCommand::Capture => self.request_capture(),
            ControlCommand::Pause => self.pause(),
            ControlCommand::Resume => self.resume(),
            ControlCommand::PickRegion => self.start_picker(),
            ControlCommand::Quit => self.quit = true,
            ControlCommand::Status => {}
            ControlCommand::Profile(name) => {
                if let Err(error) = self.apply_profile(&name) {
                    self.set_error(format!("could not switch profile: {error}"));
                }
            }
        }
    }

    fn handle_control_sync(&mut self, command: ControlCommand) -> ControlReply {
        match command {
            ControlCommand::Profile(name) => match self.apply_profile(&name) {
                Ok(()) => ControlReply::Ok,
                Err(error) => ControlReply::Error(error),
            },
            other => {
                self.handle_control(other);
                ControlReply::Ok
            }
        }
    }

    /// Applies a profile through the controller and the existing settings
    /// reload path. The previous profile stays active on any error.
    fn apply_profile(&mut self, name: &str) -> Result<(), String> {
        let previous_style = self.controller.config().general.translation_style;
        self.controller
            .select_profile(name)
            .map_err(|error| error.to_string())?;
        // `select_profile` mutates the controller before the reload comparison,
        // so a style-only profile switch would otherwise keep the old prompt in
        // the running translator while the pipeline uses the new cache key.
        if self.controller.config().general.translation_style != previous_style {
            self.translation = None;
            self.translation_loading = false;
            self.translation_failed = false;
        }
        self.on_settings_changed();
        self.refresh_tray_profiles();
        Ok(())
    }

    fn pause(&mut self) {
        if self.paused.swap(true, Ordering::SeqCst) {
            return;
        }
        self.handle_pipeline(PipelineEvent::Pause {
            now_ms: self.now_ms(),
        });
        self.status = TrayStatus::Paused;
        info!("pipeline paused");
    }

    fn resume(&mut self) {
        if !self.paused.swap(false, Ordering::SeqCst) {
            return;
        }
        if self.pipeline_active && self.pipeline.is_some() {
            self.handle_pipeline(PipelineEvent::Resume {
                now_ms: self.now_ms(),
            });
            if let Some(pipeline) = &self.pipeline {
                self.status = TrayStatus::from(&pipeline.state());
            }
        } else {
            self.ensure_ready();
        }
        info!("pipeline resumed");
    }

    fn setup_facts(&self) -> SetupFacts {
        let config = self.controller.config();
        SetupFacts {
            capture_granted: self.capture_granted.load(Ordering::SeqCst),
            region_confirmed: config.setup.region_confirmed,
            languages_confirmed: config.setup.languages_confirmed,
            credential_present: !config.translation.openai.api_key_required
                || resolve_credential(config.translation.openai.api_key.as_ref()).is_some(),
            models_ready: self.models_ready,
        }
    }

    fn ensure_ready(&mut self) {
        if self.quit || self.paused.load(Ordering::SeqCst) {
            return;
        }
        if !self.setup_facts().is_complete() {
            self.stop_idle_pipeline();
            return;
        }
        if self.manager.is_none() {
            return;
        }
        if self.ocr.is_none() && !self.ocr_loading && !self.ocr_failed {
            self.load_ocr();
            return;
        }
        if self.ocr.is_none() || self.translation_loading {
            return;
        }
        if self.translation.is_none() && !self.translation_loading && !self.translation_failed {
            self.load_translation();
            return;
        }
        if self.translation.is_none() {
            return;
        }
        if self.capture.is_none() {
            if !self.capture_starting && !self.capture_failed {
                self.start_capture();
            }
            return;
        }
        if self.mapping.is_none() {
            if self.calibration_error.is_none() {
                self.recalibrate();
            }
            return;
        }
        self.ensure_pipeline();
    }

    fn stop_idle_pipeline(&mut self) {
        if self.pipeline_active {
            self.handle_pipeline(PipelineEvent::Shutdown {
                now_ms: self.now_ms(),
            });
        }
        self.pipeline_active = false;
        self.destroy_overlay();
    }

    fn load_ocr(&mut self) {
        let Some(manager) = &self.manager else {
            return;
        };
        let Some(paths) = manager.paths() else {
            self.ocr_failed = true;
            self.set_error("OCR models are not ready");
            return;
        };
        let config = self.controller.config();
        let engine_config = PpOcrV6Config {
            inference_threads: config.ocr.threads,
            confidence_threshold: config.ocr.confidence,
            min_chars: config.ocr.min_chars,
            source_language: config.general.source_language,
            ..PpOcrV6Config::default()
        };
        let commands = self.commands.clone();
        self.ocr_loading = true;
        info!("loading OCR models");
        thread::Builder::new()
            .name("overglot-ocr-load".into())
            .spawn(move || {
                let result = PpOcrV6Engine::new(&paths, engine_config)
                    .map(|engine| OcrService::start(Box::new(engine)));
                let _ = commands.send(RuntimeCommand::OcrLoaded(result));
            })
            .expect("spawn OCR loader");
    }

    fn on_ocr_loaded(&mut self, result: Result<OcrService, OcrError>) {
        self.ocr_loading = false;
        match result {
            Ok(service) => {
                self.ocr = Some(service);
                self.ocr_warmed = false;
                self.ocr_failed = false;
                info!("OCR engine ready");
                self.ensure_ready();
            }
            Err(error) => {
                self.ocr_failed = true;
                self.set_error(format!("OCR engine failed to load: {error}"));
            }
        }
    }

    fn load_translation(&mut self) {
        let config = self.controller.config().clone();
        let provider = &config.translation.openai;
        let credential = resolve_credential(provider.api_key.as_ref());
        if provider.api_key_required && credential.is_none() {
            self.translation_failed = true;
            self.set_error("translation credential is missing");
            return;
        }
        if let Some(credential) = &credential {
            self.redactions.add_secret(credential.secret());
        }
        let extra_body = match provider.extra_body.as_deref() {
            Some(text) => match serde_json::from_str::<serde_json::Value>(text) {
                Ok(value) => Some(value),
                Err(error) => {
                    self.translation_failed = true;
                    self.set_error(format!("invalid extra translation body: {error}"));
                    return;
                }
            },
            None => None,
        };
        let preset = match provider.preset {
            ProviderPreset::DeepSeek => OpenAiPreset::DeepSeek,
            ProviderPreset::Generic => OpenAiPreset::Generic,
        };
        let client_config = OpenAiClientConfig {
            base_url: provider.base_url.clone(),
            model: provider.model.clone(),
            timeout: Duration::from_millis(provider.timeout_ms),
            stream: provider.stream,
            preset,
            extra_body,
            ..OpenAiClientConfig::default()
        };
        let api_key = credential.map(|credential| credential.secret().clone());
        let commands = self.commands.clone();
        self.translation_loading = true;
        info!("loading translation client");
        thread::Builder::new()
            .name("overglot-translation-load".into())
            .spawn(move || {
                let result = (|| {
                    let client = OpenAiClient::new(client_config, api_key)
                        .map_err(|error| error.to_string())?;
                    let translator = Arc::new(OpenAiTranslator::new(
                        client,
                        PromptBuilder::new(
                            config.translation.openai.context_lines,
                            config.translation.openai.min_context_chars,
                            config.general.translation_style,
                        ),
                    ));
                    let service = TranslationService::new(
                        translator.clone(),
                        config.translation.max_in_flight,
                    )
                    .map_err(|error| error.to_string())?;
                    service.warmup(&translator);
                    Ok(service)
                })();
                let _ = commands.send(RuntimeCommand::TranslationLoaded(Box::new(result)));
            })
            .expect("spawn translation loader");
    }

    fn on_translation_loaded(&mut self, result: Result<TranslationService, String>) {
        self.translation_loading = false;
        match result {
            Ok(service) => {
                self.translation = Some(service);
                self.translation_failed = false;
                info!("translation client ready");
                self.ensure_ready();
            }
            Err(error) => {
                self.translation_failed = true;
                self.set_error(format!("translation client failed to load: {error}"));
            }
        }
    }

    fn start_capture(&mut self) {
        let config = self.controller.config().clone();
        let plan = capture_plan(
            config.capture.output.as_deref(),
            self.active_capture_output().as_deref(),
            self.capture_starting,
            self.capture.is_some(),
            config.capture.restore_token.is_some(),
        );
        match plan {
            CapturePlan::StartWithToken => self.begin_capture(true),
            CapturePlan::StartFresh => self.begin_capture(false),
            CapturePlan::Starting | CapturePlan::AlreadyActive => {}
        }
    }

    fn request_capture(&mut self) {
        self.capture_failed = false;
        let config = self.controller.config().clone();
        let active = self.active_capture_output();
        let has_token = config.capture.restore_token.is_some();
        let use_token = has_token
            && !token_target_mismatch(
                config.capture.output.as_deref(),
                self.last_capture_output.as_deref(),
            );
        match capture_plan(
            config.capture.output.as_deref(),
            active.as_deref(),
            self.capture_starting,
            self.capture.is_some(),
            use_token,
        ) {
            CapturePlan::Starting => {
                self.status = TrayStatus::StartingCapture;
            }
            CapturePlan::AlreadyActive => {
                let name = active.as_deref().unwrap_or("the current monitor");
                self.status = TrayStatus::Capturing;
                info!("capture is already active on {name}");
            }
            CapturePlan::StartFresh => {
                if self.capture.is_some() || self.capture_starting || has_token {
                    // A token or an active session belongs to the previous
                    // monitor and must not be reused for the new target.
                    self.stop_capture_session();
                    self.clear_capture_grant("Game monitor changed: grant capture again");
                }
                self.begin_capture(false);
            }
            CapturePlan::StartWithToken => self.begin_capture(true),
        }
    }

    fn active_capture_output(&self) -> Option<String> {
        self.capture_output.clone().or_else(|| {
            self.capture_info
                .as_ref()
                .and_then(CaptureInfo::mapping)
                .map(str::to_owned)
        })
    }

    fn begin_capture(&mut self, use_token: bool) {
        if self.capture_starting {
            return;
        }
        let config = self.controller.config().clone();
        let used_token = use_token && config.capture.restore_token.is_some();
        let token = used_token
            .then(|| {
                config
                    .capture
                    .restore_token
                    .as_ref()
                    .map(overglot_core::SecretString::expose)
            })
            .flatten();
        let Ok(request) = build_capture_request(
            config.capture.fps,
            config.region,
            config.capture.output.as_deref(),
            token,
        ) else {
            self.set_error("capture settings are invalid");
            return;
        };
        let requested_output = config.capture.output.clone();
        self.capture_generation = self.capture_generation.wrapping_add(1);
        let generation = self.capture_generation;
        self.capture_used_token = used_token;
        self.capture_frames_seen = 0;
        let commands = self.commands.clone();
        self.capture_starting = true;
        self.status = TrayStatus::StartingCapture;
        info!("starting portal capture");
        thread::Builder::new()
            .name("overglot-capture-start".into())
            .spawn(move || {
                let result = (|| -> Result<StartedCapture, CaptureError> {
                    let mut backend: Box<dyn CaptureBackend> = Box::new(PortalBackend::new());
                    let source = backend.start(request)?;
                    let info = source.info().clone();
                    let (mapping, calibration) = match query_outputs() {
                        Ok(outputs) => {
                            validate_configured_output(
                                &info,
                                &outputs,
                                requested_output.as_deref(),
                            )?;
                            match calibrate(&info, &outputs, requested_output.as_deref(), None) {
                                Ok(mapping) => (Some(mapping), None),
                                Err(error) => (None, Some(error.to_string())),
                            }
                        }
                        Err(error) => (None, Some(error.to_string())),
                    };
                    Ok(StartedCapture {
                        backend,
                        info,
                        source,
                        mapping,
                        calibration,
                        requested_output,
                    })
                })();
                let _ = commands.send(RuntimeCommand::CaptureStarted { generation, result });
            })
            .expect("spawn capture starter");
    }

    fn on_capture_started(
        &mut self,
        generation: u64,
        result: Result<StartedCapture, CaptureError>,
    ) {
        if generation != self.capture_generation {
            info!("ignoring a stale capture start result");
            return;
        }
        self.capture_starting = false;
        match result {
            Ok(started) => {
                self.capture_granted.store(true, Ordering::SeqCst);
                self.capture_failed = false;
                if let Some(token) = started.info.restore_token() {
                    self.persist_restore_token(token.clone());
                }
                info!(
                    "capture stream {}x{} mapping={:?}",
                    started.info.stream_width(),
                    started.info.stream_height(),
                    started.info.mapping()
                );
                self.last_capture_output = started
                    .info
                    .mapping()
                    .map(str::to_owned)
                    .or_else(|| started.requested_output.clone());
                self.capture_info = Some(started.info);
                self.capture_output = started.requested_output;
                self.capture_backend = Some(started.backend);
                self.capture = Some(started.source);
                self.mapping = started.mapping;
                self.calibration_error = started.calibration;
                self.capture_frames_seen = 0;
                if let Some(error) = &self.calibration_error {
                    self.set_error(format!("overlay calibration failed: {error}"));
                } else {
                    self.status = TrayStatus::Capturing;
                }
                self.ensure_ready();
            }
            Err(error) => {
                self.capture_failed = true;
                self.capture_used_token = false;
                self.capture_frames_seen = 0;
                match error {
                    CaptureError::RestoreTokenRejected => self.clear_capture_grant(
                        "The stored capture permission was rejected; grant capture again",
                    ),
                    CaptureError::RestoreTimedOut => self.clear_capture_grant(
                        "The stored capture grant did not restore in time; grant capture again",
                    ),
                    CaptureError::WrongOutput { captured, expected } => self.clear_capture_grant(
                        format!(
                            "Portal captured {captured} but the game monitor is {expected}; grant capture again"
                        ),
                    ),
                    CaptureError::PermissionDenied(message) => {
                        self.set_error(format!("Capture permission was denied: {message}"));
                    }
                    other => self.set_error(format!("Capture failed: {other}")),
                }
            }
        }
    }

    fn stop_capture_session(&mut self) {
        // Invalidate a start that may still be in flight.
        self.capture_generation = self.capture_generation.wrapping_add(1);
        self.capture_starting = false;
        self.capture_backend = None;
        self.capture = None;
        self.capture_info = None;
        self.capture_output = None;
        self.mapping = None;
        self.calibration_error = None;
        self.capture_used_token = false;
        self.capture_frames_seen = 0;
        if self.pipeline_active {
            self.handle_pipeline(PipelineEvent::SourceEnded {
                now_ms: self.now_ms(),
            });
        }
        self.pipeline_active = false;
        self.destroy_overlay();
    }

    fn clear_capture_grant(&mut self, message: impl Into<String>) {
        self.capture_granted.store(false, Ordering::SeqCst);
        if let Err(error) = self.controller.clear_restore_token() {
            warn!("could not clear the capture grant: {error}");
        }
        self.set_error(message);
    }

    fn reset_capture_for_target_change(&mut self) {
        self.stop_capture_session();
        self.clear_capture_grant("Game monitor changed: grant capture again");
    }

    fn persist_restore_token(&mut self, token: overglot_core::SecretString) {
        // Reload first so a concurrently open settings window does not lose
        // its saved changes.
        self.controller.reload();
        let current = self
            .controller
            .config()
            .capture
            .restore_token
            .as_ref()
            .map(overglot_core::SecretString::expose);
        if current != Some(token.expose()) {
            if let Err(error) = self.controller.set_restore_token(Some(token.clone())) {
                warn!("could not store the capture token: {error}");
            } else {
                self.redactions.add_secret(&token);
                info!("capture restore token stored");
            }
        }
    }

    fn recalibrate(&mut self) {
        let Some(info) = &self.capture_info else {
            return;
        };
        match query_outputs() {
            Ok(outputs) => match calibrate(
                info,
                &outputs,
                self.controller.config().capture.output.as_deref(),
                None,
            ) {
                Ok(mapping) => {
                    self.mapping = Some(mapping);
                    self.calibration_error = None;
                    self.ensure_ready();
                }
                Err(error) => {
                    self.mapping = None;
                    self.calibration_error = Some(error.to_string());
                    self.set_error(format!("overlay calibration failed: {error}"));
                }
            },
            Err(error) => {
                self.mapping = None;
                self.calibration_error = Some(error.to_string());
                self.set_error(format!("could not read output geometry: {error}"));
            }
        }
    }

    fn ensure_pipeline(&mut self) {
        if self.pipeline_active || self.paused.load(Ordering::SeqCst) {
            return;
        }
        let Some(mapping) = &self.mapping else {
            return;
        };
        if self.ocr.is_none() || self.translation.is_none() {
            return;
        }
        let config = self.pipeline_config();
        let cache = match default_translation_cache_path() {
            Some(path) => {
                let cache = TranslationCache::open(&path, PersistentCacheConfig::default());
                if let Some(error) = cache.persistence_error() {
                    warn!(%error, "translation cache persistence is degraded");
                }
                cache
            }
            None => {
                warn!("no XDG cache directory: translation cache will not persist");
                TranslationCache::new(DEFAULT_HOT_CAPACITY)
            }
        };
        let mut pipeline = Pipeline::with_cache(config, cache);
        let _ = pipeline.start();
        if let Ok(rect) = mapping.stream_rect(self.controller.config().region)
            && !self.ocr_warmed
            && let Some(ocr) = &self.ocr
        {
            ocr.warmup(rect.width(), rect.height());
        }
        self.pipeline = Some(pipeline);
        self.pipeline_active = true;
        self.calibration_error = None;
        self.status = TrayStatus::Capturing;
        info!("pipeline started");
    }

    fn pipeline_config(&self) -> PipelineConfig {
        let config = self.controller.config();
        let text_reveal = config.dialogue.text_reveal;
        PipelineConfig {
            settle_ms: text_reveal.effective_settle_ms(config.pipeline.settle_ms),
            growth_settle_ms: text_reveal
                .effective_growth_settle_ms(config.pipeline.growth_settle_ms),
            similarity: config.pipeline.similarity,
            linger_ms: config.pipeline.linger_ms,
            min_text_chars: config.pipeline.min_text_chars,
            context_lines: config.translation.openai.context_lines,
            min_context_chars: config.translation.openai.min_context_chars,
            target_language: config.general.target_language.clone(),
            game_notes: config.general.game_notes.clone(),
            translation_style: config.general.translation_style,
            provider: config.translation.openai.provider_id(),
            model: config.translation.openai.model.clone(),
            advance_mode: config.dialogue.advance_mode,
            min_visible_ms: config.dialogue.min_visible_ms,
            max_pending_lines: config.dialogue.max_pending_lines,
            history_slots: config.overlay.style.history_slots,
            slot_lines: config.overlay.style.slot_lines,
            placeholder: config.overlay.style.placeholder,
            max_in_flight: config.translation.max_in_flight,
        }
    }

    fn poll_picker(&mut self) {
        let Some(picker) = self.picker.as_mut() else {
            return;
        };
        let Some(result) = picker.try_result() else {
            return;
        };
        self.picker = None;
        let restore = self.latest_panel.clone();
        match result {
            Ok(PickerOutcome::Confirmed(region)) => match self.controller.set_region(region) {
                Ok(()) => {
                    self.on_settings_changed();
                    self.with_picker_state(|state| {
                        mark_picker_finished(state, true, "Subtitle region saved");
                    });
                    info!("subtitle region updated by the on-screen picker");
                }
                Err(error) => {
                    self.fail_picker(format!("could not save the subtitle region: {error}"));
                }
            },
            Ok(PickerOutcome::Cancelled) => {
                self.with_picker_state(|state| {
                    mark_picker_finished(state, false, "Region selection cancelled");
                });
            }
            Err(error) => self.fail_picker(error),
        }
        if let Some(panel) = restore {
            self.show_overlay(&panel);
        }
    }

    fn start_picker(&mut self) {
        if self.picker.is_some() {
            info!("region picker is already open");
            return;
        }
        let config = self.controller.config().clone();
        let outputs = match query_outputs() {
            Ok(outputs) => outputs,
            Err(error) => {
                self.fail_picker(format!(
                    "on-screen region selection is unavailable: {error}"
                ));
                return;
            }
        };
        let mapped = self
            .mapping
            .as_ref()
            .map(|mapping| mapping.output().clone());
        let capture_stream = self
            .capture_info
            .as_ref()
            .map(|info| (info.stream_width(), info.stream_height()));
        let request = match picker_request(
            &outputs,
            config.capture.output.as_deref(),
            mapped.as_ref(),
            capture_stream,
            config.region,
        ) {
            Ok(request) => request,
            Err(error) => {
                self.fail_picker(error);
                return;
            }
        };
        match PickerSession::start(request) {
            Ok(session) => {
                self.hide_overlay_surface();
                self.picker = Some(Box::new(session));
                self.with_picker_state(|state| {
                    mark_picker_active(state, "Drag over the subtitle area on the game screen");
                });
                info!("on-screen region picker opened");
            }
            Err(error) => self.fail_picker(error),
        }
    }

    fn fail_picker(&mut self, message: impl ToString) {
        let message = message.to_string();
        warn!("{message}");
        self.with_picker_state(|state| {
            mark_picker_finished(state, false, message.clone());
        });
    }

    fn with_picker_state(&self, edit: impl FnOnce(&mut PickerUiState)) {
        let mut state = self
            .picker_state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        edit(&mut state);
    }

    fn poll_capture(&mut self) {
        let mut latest = None;
        let mut ended = None;
        if let Some(source) = &mut self.capture {
            latest = source.latest();
            if source.is_ended() {
                ended = Some(
                    source
                        .ended_reason()
                        .unwrap_or_else(|| "capture stream ended".into()),
                );
            }
        }
        if let Some(frame) = latest {
            self.capture_frames_seen = self.capture_frames_seen.saturating_add(1);
            if self.picker.is_none() && self.pipeline_active && !self.paused.load(Ordering::SeqCst)
            {
                // OCR and translation work on the confirmed subtitle region,
                // never on the whole monitor.
                match crop_region(&frame, self.controller.config().region) {
                    Ok(cropped) => {
                        self.handle_pipeline(PipelineEvent::Frame {
                            now_ms: self.now_ms(),
                            frame: cropped,
                        });
                        self.refresh_status_from_pipeline();
                    }
                    Err(error) => {
                        warn!("could not crop the subtitle region: {error}");
                    }
                }
            }
        }
        if let Some(reason) = ended {
            self.capture_backend = None;
            self.capture = None;
            self.capture_info = None;
            self.capture_output = None;
            self.mapping = None;
            self.capture_failed = true;
            if self.pipeline_active {
                self.handle_pipeline(PipelineEvent::SourceEnded {
                    now_ms: self.now_ms(),
                });
            }
            self.pipeline_active = false;
            self.destroy_overlay();
            if self.capture_used_token && self.capture_frames_seen == 0 {
                // KWin can accept a restore token but fail to recreate the
                // PipeWire stream. Drop the dead token so the next attempt
                // opens a fresh permission dialog instead of hanging on it.
                self.capture_granted.store(false, Ordering::SeqCst);
                if let Err(error) = self.controller.clear_restore_token() {
                    warn!("could not clear the stale capture token: {error}");
                }
                self.set_error(format!(
                    "{reason}; the stored capture permission did not restore the stream, grant capture again"
                ));
            } else {
                self.set_error(reason);
            }
            self.capture_used_token = false;
            self.capture_frames_seen = 0;
        }
    }

    fn poll_services(&mut self) {
        let mut ocr_events = Vec::new();
        if let Some(ocr) = &self.ocr {
            while let Some(event) = ocr.try_event() {
                ocr_events.push(event);
            }
        }
        for event in ocr_events {
            match event {
                OcrEvent::Warmup(Ok(())) => {
                    self.ocr_warmed = true;
                }
                OcrEvent::Warmup(Err(error)) => {
                    self.ocr_failed = true;
                    self.set_error(format!("OCR warmup failed: {error}"));
                }
                OcrEvent::Result {
                    generation,
                    outcome,
                    duration_ms,
                } => {
                    if self.pipeline_active {
                        self.handle_pipeline(PipelineEvent::OcrResult {
                            now_ms: self.now_ms(),
                            generation,
                            outcome,
                            duration_ms,
                        });
                        self.refresh_status_from_pipeline();
                    }
                }
            }
        }

        let mut translation_events: Vec<TranslationEvent> = Vec::new();
        if let Some(translation) = &mut self.translation {
            while let Some(event) = translation.try_event() {
                translation_events.push(event);
            }
        }
        for event in translation_events {
            if !self.pipeline_active {
                continue;
            }
            match event {
                TranslationEvent::Delta {
                    tag,
                    text,
                    elapsed_ms,
                } => self.handle_pipeline(PipelineEvent::TranslationDelta {
                    now_ms: self.now_ms(),
                    tag,
                    text,
                    elapsed_ms,
                }),
                TranslationEvent::Finished {
                    tag,
                    result,
                    duration_ms,
                } => self.handle_pipeline(PipelineEvent::TranslationResult {
                    now_ms: self.now_ms(),
                    tag,
                    result,
                    duration_ms,
                }),
            }
            self.refresh_status_from_pipeline();
        }

        let mut overlay_events = Vec::new();
        if let Some(overlay) = &mut self.overlay {
            while let Some(event) = overlay.poll_event() {
                overlay_events.push(event);
            }
        }
        for event in overlay_events {
            match event {
                OverlayEvent::Rendered { duration_ms } => {
                    if self.pipeline_active {
                        self.handle_pipeline(PipelineEvent::OverlayStats {
                            render_ms: Some(duration_ms),
                            superseded: 0,
                        });
                    }
                    debug!(duration_ms, "overlay rendered");
                }
                OverlayEvent::Superseded { count } => {
                    if self.pipeline_active {
                        self.handle_pipeline(PipelineEvent::OverlayStats {
                            render_ms: None,
                            superseded: count,
                        });
                    }
                    debug!(count, "overlay updates superseded");
                }
                OverlayEvent::Failed(error) => {
                    self.overlay = None;
                    self.set_error(format!("overlay failed: {error}"));
                }
            }
        }
    }

    fn tick(&mut self) {
        if self.pipeline_active && !self.paused.load(Ordering::SeqCst) {
            self.handle_pipeline(PipelineEvent::Tick {
                now_ms: self.now_ms(),
            });
            self.refresh_status_from_pipeline();
        }
    }

    fn apply_actions(&mut self, actions: Vec<PipelineAction>) {
        for action in actions {
            match action {
                PipelineAction::RunOcr { frame, generation } => {
                    if let Some(ocr) = &self.ocr {
                        if !ocr.submit(frame, generation) {
                            warn!("OCR queue is full; dropping a frame");
                        }
                    } else {
                        self.set_error("OCR is not ready");
                    }
                }
                PipelineAction::Translate { request, tag, .. } => {
                    if let Some(translation) = &mut self.translation {
                        translation.start(*request, tag);
                    } else {
                        self.set_error("translation is not ready");
                    }
                }
                PipelineAction::CancelTranslation { seq, revision } => {
                    if let Some(translation) = &mut self.translation {
                        translation.cancel_line(seq, revision);
                    }
                }
                PipelineAction::CancelAllTranslations => {
                    if let Some(translation) = &mut self.translation {
                        translation.cancel_all();
                    }
                }
                PipelineAction::ShowPanel(panel) => self.show_overlay(&panel),
                PipelineAction::Hide => self.hide_overlay(),
                PipelineAction::DestroyOverlay => self.destroy_overlay(),
                PipelineAction::Status(event) => debug!("pipeline status: {event:?}"),
            }
        }
    }

    fn show_overlay(&mut self, panel: &PanelContent) {
        self.latest_panel = Some(panel.clone());
        debug!(
            entries = panel.len(),
            current = panel.current().map(|entry| entry.text()),
            "showing overlay panel"
        );
        if self.picker.is_some() {
            return;
        }
        if let Err(error) = self.ensure_overlay() {
            self.set_error(format!("overlay is unavailable: {error}"));
            return;
        }
        if let Some(overlay) = &mut self.overlay
            && let Err(error) = overlay.show(panel)
        {
            self.overlay = None;
            self.set_error(format!("overlay failed: {error}"));
        }
    }

    fn ensure_overlay(&mut self) -> Result<(), String> {
        if self.overlay.is_some() {
            return Ok(());
        }
        let mapping = self
            .mapping
            .as_ref()
            .ok_or_else(|| "capture is not calibrated".to_owned())?;
        let config = self.controller.config().clone();
        let region = mapping
            .logical_rect(config.region)
            .map_err(|error| error.to_string())?;
        let request = OverlayRequest::new(mapping.output().clone(), region, config.overlay.style)
            .map_err(|error| error.to_string())?;
        debug!(
            output = request.output().name(),
            region = ?request.avoid_region(),
            "creating overlay surface"
        );
        let overlay = self
            .overlay_backend
            .create(request)
            .map_err(|error| error.to_string())?;
        self.overlay = Some(overlay);
        debug!("overlay surface ready");
        Ok(())
    }

    fn hide_overlay(&mut self) {
        self.latest_panel = None;
        self.hide_overlay_surface();
    }

    fn hide_overlay_surface(&mut self) {
        if let Some(overlay) = &mut self.overlay {
            let _ = overlay.hide();
        }
    }

    fn destroy_overlay(&mut self) {
        self.latest_panel = None;
        if let Some(mut overlay) = self.overlay.take() {
            overlay.destroy();
        }
    }

    fn on_settings_changed(&mut self) {
        let old = self.controller.config().clone();
        self.controller.reload();
        let new = self.controller.config().clone();
        if let Some(credential) = resolve_credential(new.translation.openai.api_key.as_ref()) {
            self.redactions.add_secret(credential.secret());
        }
        if let Some(token) = &new.capture.restore_token {
            self.redactions.add_secret(token);
        }
        self.refresh_models_ready();

        let active_output = self.active_capture_output();
        if capture_target_changed(
            old.capture.output.as_deref(),
            new.capture.output.as_deref(),
            active_output.as_deref(),
        ) {
            self.reset_capture_for_target_change();
        }

        let ocr_changed = old.general.source_language != new.general.source_language
            || old.ocr.confidence != new.ocr.confidence
            || old.ocr.min_chars != new.ocr.min_chars
            || old.ocr.threads != new.ocr.threads;
        let translation_changed = old.general.translation_style != new.general.translation_style
            || old.translation.openai.base_url != new.translation.openai.base_url
            || old.translation.openai.preset != new.translation.openai.preset
            || old.translation.openai.model != new.translation.openai.model
            || old.translation.openai.timeout_ms != new.translation.openai.timeout_ms
            || old.translation.openai.context_lines != new.translation.openai.context_lines
            || old.translation.openai.min_context_chars != new.translation.openai.min_context_chars
            || old.translation.openai.stream != new.translation.openai.stream
            || old.translation.openai.extra_body != new.translation.openai.extra_body
            || old.translation.openai.api_key_required != new.translation.openai.api_key_required
            || old.translation.openai.api_key != new.translation.openai.api_key;
        if old.translation.max_in_flight != new.translation.max_in_flight
            && let Some(translation) = &mut self.translation
        {
            translation.set_max_in_flight(new.translation.max_in_flight);
        }
        let capture_changed =
            old.capture.fps != new.capture.fps || old.capture.backend != new.capture.backend;

        if ocr_changed || translation_changed {
            self.stop_idle_pipeline();
        }
        if ocr_changed {
            self.ocr = None;
            self.ocr_loading = false;
            self.ocr_failed = false;
            self.ocr_warmed = false;
        }
        if translation_changed {
            self.translation = None;
            self.translation_loading = false;
            self.translation_failed = false;
        }
        if !ocr_changed && self.ocr.is_none() && self.models_ready && self.ocr_failed {
            self.ocr_failed = false;
        }
        if !translation_changed
            && self.translation.is_none()
            && self.translation_failed
            && (!new.translation.openai.api_key_required
                || resolve_credential(new.translation.openai.api_key.as_ref()).is_some())
        {
            self.translation_failed = false;
        }
        if capture_changed && (self.capture.is_some() || self.capture_starting) {
            self.stop_capture_session();
            self.capture_failed = false;
        }
        if self.pipeline_active {
            let config = self.pipeline_config();
            self.handle_pipeline(PipelineEvent::SettingsChanged {
                now_ms: self.now_ms(),
                config,
            });
        }
        self.destroy_overlay();
        self.calibration_error = None;
        self.recalibrate();
        self.refresh_tray_profiles();
        self.ensure_ready();
    }

    fn refresh_tray_profiles(&self) {
        if let Some(tray) = &self.tray {
            tray.set_profiles(
                self.controller.profile_summaries(),
                self.controller.active_profile_name().to_owned(),
            );
        }
    }

    fn refresh_models_ready(&mut self) {
        self.models_ready = self
            .manager
            .as_ref()
            .is_some_and(|manager| manager.verify().is_ok());
    }

    fn periodic_setup(&mut self) {
        if let Some(child) = &mut self.settings_child
            && !matches!(child.try_wait(), Ok(None))
        {
            self.settings_child = None;
        }
        if self.last_setup_check.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last_setup_check = Instant::now();
        self.ensure_ready();
    }

    fn refresh_status_from_pipeline(&mut self) {
        if let Some(pipeline) = &self.pipeline {
            self.status = TrayStatus::from(&pipeline.state());
        }
    }

    fn set_error(&mut self, message: impl Into<String>) {
        let message = message.into();
        error!("{message}");
        self.status = TrayStatus::Error(message);
    }

    fn publish_status(&mut self) {
        if self.last_diagnostics_log.elapsed() >= Duration::from_secs(2)
            && let Some(pipeline) = &self.pipeline
        {
            self.last_diagnostics_log = Instant::now();
            let diagnostics = pipeline.diagnostics();
            debug!(
                recognized = diagnostics.lines_recognized,
                translated = diagnostics.lines_translated,
                displayed = diagnostics.lines_displayed,
                queue = diagnostics.display_queue_depth,
                drops = diagnostics.display_drops,
                short = diagnostics.short_text_ignored,
                duplicates = diagnostics.duplicate_lines_suppressed,
                transient = diagnostics.transient_lines_dropped,
                truncated = diagnostics.truncated_variants_suppressed,
                last_skip = ?diagnostics.last_skip_reason,
                "pipeline diagnostics"
            );
        }
        let text = self.status.label();
        *self
            .status_text
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = text;
        if self.last_tray_status.as_ref() != Some(&self.status) {
            if let Some(tray) = &self.tray {
                tray.set_status(self.status.clone());
            }
            self.last_tray_status = Some(self.status.clone());
        }
    }

    fn spawn_tray(&mut self) {
        let (tray_tx, tray_rx) = mpsc::channel();
        match TrayHandle::spawn(tray_tx) {
            Ok(tray) => {
                self.tray = Some(tray);
                self.refresh_tray_profiles();
                let commands = self.commands.clone();
                thread::Builder::new()
                    .name("overglot-tray-actions".into())
                    .spawn(move || {
                        while let Ok(action) = tray_rx.recv() {
                            if commands.send(RuntimeCommand::Tray(action)).is_err() {
                                break;
                            }
                        }
                    })
                    .expect("spawn tray action thread");
            }
            Err(error) => warn!("tray is unavailable: {error}"),
        }
    }

    fn spawn_control(&mut self, server: ControlServer) {
        if let Err(error) = server.set_nonblocking(true) {
            warn!("control socket is unavailable: {error}");
            return;
        }
        let commands = self.commands.clone();
        let status = self.status_text.clone();
        let shutdown = self.control_shutdown.clone();
        self.control_thread = thread::Builder::new()
            .name("overglot-control".into())
            .spawn(move || {
                while !shutdown.load(Ordering::SeqCst) {
                    match server.accept() {
                        Ok(mut connection) => {
                            let command = connection.read_command();
                            match command {
                                Ok(ControlCommand::Status) => {
                                    let text = status
                                        .lock()
                                        .unwrap_or_else(|error| error.into_inner())
                                        .clone();
                                    let _ = connection.reply(&ControlReply::Status(text));
                                }
                                Ok(ControlCommand::Profile(name)) => {
                                    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
                                    let sent = commands
                                        .send(RuntimeCommand::ControlSync(
                                            ControlCommand::Profile(name),
                                            reply_tx,
                                        ))
                                        .is_ok();
                                    let reply = if sent {
                                        reply_rx.recv_timeout(Duration::from_secs(3)).unwrap_or(
                                            ControlReply::Error(
                                                "the runtime did not apply the profile".into(),
                                            ),
                                        )
                                    } else {
                                        ControlReply::Error("runtime stopped".into())
                                    };
                                    let _ = connection.reply(&reply);
                                }
                                Ok(command) => {
                                    let sent =
                                        commands.send(RuntimeCommand::Control(command)).is_ok();
                                    let reply = if sent {
                                        ControlReply::Ok
                                    } else {
                                        ControlReply::Error("runtime stopped".into())
                                    };
                                    let _ = connection.reply(&reply);
                                }
                                Err(error) => {
                                    let _ =
                                        connection.reply(&ControlReply::Error(error.to_string()));
                                }
                            }
                        }
                        Err(ControlError::Io(error))
                            if error.kind() == std::io::ErrorKind::WouldBlock =>
                        {
                            thread::sleep(Duration::from_millis(50));
                        }
                        Err(ControlError::Io(error))
                            if error.kind() == std::io::ErrorKind::Interrupted => {}
                        Err(error) => {
                            warn!("control socket failed: {error}");
                            break;
                        }
                    }
                }
            })
            .ok();
    }

    fn open_settings(&mut self) {
        // A Wayland window cannot be raised from another process. Replace any
        // still-running settings window so a tray click always produces a
        // visible window instead of silently focusing a hidden one.
        if let Some(mut child) = self.settings_child.take()
            && matches!(child.try_wait(), Ok(None))
        {
            let _ = child.kill();
            let _ = child.wait();
        }
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(error) => {
                self.set_error(format!("could not locate overglot: {error}"));
                return;
            }
        };
        let spawned = Command::new(exe)
            .arg("settings")
            .arg("--client")
            .arg("--config")
            .arg(self.controller.path())
            .stdin(Stdio::null())
            .spawn();
        match spawned {
            Ok(child) => self.settings_child = Some(child),
            Err(error) => self.set_error(format!("could not open settings: {error}")),
        }
    }

    fn shutdown(&mut self) {
        info!("overglot shutting down");
        if let Some(mut child) = self.settings_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.picker = None;
        if self.pipeline_active {
            self.handle_pipeline(PipelineEvent::Shutdown {
                now_ms: self.now_ms(),
            });
        }
        self.pipeline_active = false;
        self.destroy_overlay();
        self.capture_backend = None;
        self.capture = None;
        self.capture_info = None;
        self.capture_output = None;
        self.ocr = None;
        self.translation = None;
        self.control_shutdown.store(true, Ordering::SeqCst);
        if let Some(thread) = self.control_thread.take() {
            let _ = thread.join();
        }
        if let Some(tray) = self.tray.take() {
            tray.shutdown();
        }
        self.status = TrayStatus::Idle;
        self.publish_status();
    }
}

pub fn control_socket_path() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("overglot-{}", rustix::process::getuid().as_raw()))
        });
    base.join("overglot").join("control.sock")
}

#[cfg(test)]
mod tests {
    use std::{
        collections::VecDeque,
        sync::{Arc, Mutex},
        time::Duration,
    };

    use async_trait::async_trait;
    use overglot_core::{
        Frame, Language, OcrOutcome, OverlayBackend, OverlayError, OverlayEvent, OverlayHandle,
        OverlayRequest, PanelContent, PanelEntry, Region, TextRevealMode, TranslationError,
        TranslationRequest, TranslationStyle, Translator,
    };
    use overglot_overlay::picker::PickerError;
    use overglot_settings::DEFAULT_PROFILE_SLUG;

    use super::*;
    use crate::pipeline::state::{Pipeline, PipelineConfig, PipelineEvent, PipelineState};

    type ShownPanels = Arc<Mutex<Vec<PanelContent>>>;
    type HideCount = Arc<Mutex<usize>>;
    type OverlayEvents = Arc<Mutex<VecDeque<OverlayEvent>>>;
    type OverlayCreates = Arc<Mutex<usize>>;
    type OverlayPollGate = Arc<Mutex<usize>>;

    struct FakeOverlay {
        shown: ShownPanels,
        hides: HideCount,
        events: OverlayEvents,
        poll_gate: OverlayPollGate,
    }

    impl OverlayHandle for FakeOverlay {
        fn show(&mut self, panel: &PanelContent) -> Result<(), OverlayError> {
            self.shown.lock().unwrap().push(panel.clone());
            Ok(())
        }

        fn hide(&mut self) -> Result<(), OverlayError> {
            *self.hides.lock().unwrap() += 1;
            Ok(())
        }

        fn destroy(&mut self) {
            *self.hides.lock().unwrap() += 1;
        }

        fn poll_event(&mut self) -> Option<OverlayEvent> {
            let mut gate = self.poll_gate.lock().unwrap();
            if *gate > 0 {
                *gate -= 1;
                return None;
            }
            drop(gate);
            self.events.lock().unwrap().pop_front()
        }
    }

    struct FakeOverlayBackend {
        shown: ShownPanels,
        hides: HideCount,
        events: OverlayEvents,
        poll_gate: OverlayPollGate,
        creates: OverlayCreates,
    }

    impl OverlayBackend for FakeOverlayBackend {
        fn name(&self) -> &'static str {
            "fake-overlay"
        }

        fn create(
            &mut self,
            _request: OverlayRequest,
        ) -> Result<Box<dyn OverlayHandle>, OverlayError> {
            *self.creates.lock().unwrap() += 1;
            Ok(Box::new(FakeOverlay {
                shown: Arc::clone(&self.shown),
                hides: Arc::clone(&self.hides),
                events: Arc::clone(&self.events),
                poll_gate: Arc::clone(&self.poll_gate),
            }))
        }
    }

    struct FakeCapture {
        info: CaptureInfo,
    }

    impl FrameSource for FakeCapture {
        fn info(&self) -> &CaptureInfo {
            &self.info
        }

        fn latest(&mut self) -> Option<Frame> {
            None
        }

        fn is_ended(&self) -> bool {
            false
        }
    }

    fn fake_capture(output: &str) -> Box<dyn FrameSource> {
        Box::new(FakeCapture {
            info: CaptureInfo::new(2560, 1440, Some(output.into()), None),
        })
    }

    fn set_capture(runtime: &mut Runtime, output: &str) {
        runtime.capture = Some(fake_capture(output));
        runtime.capture_info = Some(CaptureInfo::new(2560, 1440, Some(output.into()), None));
        runtime.capture_output = Some(output.into());
    }

    fn set_grant(runtime: &mut Runtime, token: &str) {
        runtime
            .controller
            .set_restore_token(Some(overglot_core::SecretString::new(token)))
            .unwrap();
        runtime.capture_granted.store(true, Ordering::SeqCst);
    }

    struct FakeTranslator;

    struct FakePicker {
        result: Option<Result<PickerOutcome, PickerError>>,
        cancelled: bool,
    }

    impl ActivePicker for FakePicker {
        fn try_result(&mut self) -> Option<Result<PickerOutcome, PickerError>> {
            self.result.take()
        }

        fn cancel(&mut self) {
            self.cancelled = true;
        }
    }

    fn fake_picker(result: Option<Result<PickerOutcome, PickerError>>) -> Box<dyn ActivePicker> {
        Box::new(FakePicker {
            result,
            cancelled: false,
        })
    }

    #[async_trait]
    impl Translator for FakeTranslator {
        fn name(&self) -> &str {
            "fake"
        }

        async fn translate(
            &self,
            request: &TranslationRequest,
        ) -> Result<String, TranslationError> {
            Ok(format!("переведено {}", request.source_text()))
        }
    }

    fn frame(seed: u8) -> Frame {
        let mut bytes = vec![seed; 20 * 20 * 4];
        for (index, byte) in bytes.iter_mut().enumerate() {
            if index % 4 == 3 {
                *byte = 255;
            }
        }
        Frame::new(1, 1, 20, 20, bytes).unwrap()
    }

    fn test_runtime_with_overlay() -> (
        Runtime,
        ShownPanels,
        HideCount,
        OverlayEvents,
        OverlayCreates,
        OverlayPollGate,
    ) {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir()
            .join(format!("overglot-runtime-test-{nonce}"))
            .join("config.toml");
        let controller = SettingsController::load(path);
        let mut runtime = Runtime::new(controller, RedactionRegistry::default());
        let shown = Arc::new(Mutex::new(Vec::new()));
        let hides = Arc::new(Mutex::new(0));
        let events = Arc::new(Mutex::new(VecDeque::new()));
        let creates = Arc::new(Mutex::new(0));
        let poll_gate = Arc::new(Mutex::new(0));
        runtime.overlay = Some(Box::new(FakeOverlay {
            shown: shown.clone(),
            hides: hides.clone(),
            events: events.clone(),
            poll_gate: poll_gate.clone(),
        }));
        runtime.overlay_backend = Box::new(FakeOverlayBackend {
            shown: shown.clone(),
            hides: hides.clone(),
            events: events.clone(),
            poll_gate: poll_gate.clone(),
            creates: creates.clone(),
        });
        runtime.translation = Some(
            TranslationService::new(Arc::new(FakeTranslator), 2).expect("translation service"),
        );
        (runtime, shown, hides, events, creates, poll_gate)
    }

    fn test_runtime() -> (Runtime, ShownPanels, HideCount) {
        let (runtime, shown, hides, _, _, _) = test_runtime_with_overlay();
        (runtime, shown, hides)
    }

    fn test_mapping() -> overglot_capture::mapping::GeometryMapping {
        let info = CaptureInfo::new(2560, 1440, Some("HDMI-A-1".into()), None);
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 2560, 1440, 1.0).unwrap();
        overglot_capture::mapping::calibrate(&info, &[output], None, None).unwrap()
    }

    #[test]
    fn runtime_drains_overlay_events_into_diagnostics() {
        let (mut runtime, _, _, events, _, _) = test_runtime_with_overlay();
        let mut pipeline = Pipeline::new(PipelineConfig::default());
        let _ = pipeline.start();
        runtime.pipeline = Some(pipeline);
        runtime.pipeline_active = true;
        events
            .lock()
            .unwrap()
            .push_back(OverlayEvent::Rendered { duration_ms: 12 });
        events
            .lock()
            .unwrap()
            .push_back(OverlayEvent::Superseded { count: 3 });

        runtime.poll_services();

        let diagnostics = runtime.pipeline.as_ref().unwrap().diagnostics();
        assert_eq!(diagnostics.overlay_renders, 1);
        assert_eq!(diagnostics.overlay_last_render_ms, Some(12));
        assert_eq!(diagnostics.overlay_superseded_updates, 3);
    }

    #[test]
    fn overlay_failure_drops_the_handle_and_the_next_panel_recreates_it() {
        let (mut runtime, shown, _, events, creates, _) = test_runtime_with_overlay();
        runtime.mapping = Some(test_mapping());
        let panel = PanelContent::new(vec![PanelEntry::current("Привет")]);

        runtime.show_overlay(&panel);
        assert!(runtime.overlay.is_some());

        events
            .lock()
            .unwrap()
            .push_back(OverlayEvent::Failed(OverlayError::Render("boom".into())));
        runtime.poll_services();

        assert!(runtime.overlay.is_none());
        assert!(matches!(runtime.status, TrayStatus::Error(_)));

        runtime.show_overlay(&panel);
        assert_eq!(*creates.lock().unwrap(), 1);
        assert_eq!(shown.lock().unwrap().len(), 2);
        assert!(runtime.overlay.is_some());
    }

    #[test]
    fn delayed_overlay_events_do_not_stall_pipeline_processing() {
        let (mut runtime, shown, _, events, _, gate) = test_runtime_with_overlay();
        let mut pipeline = Pipeline::new(PipelineConfig {
            settle_ms: 0,
            min_text_chars: 0,
            ..PipelineConfig::default()
        });
        let _ = pipeline.start();
        runtime.pipeline = Some(pipeline);
        runtime.pipeline_active = true;
        *gate.lock().unwrap() = 2;
        events
            .lock()
            .unwrap()
            .push_back(OverlayEvent::Rendered { duration_ms: 9 });

        let first = PanelContent::new(vec![PanelEntry::current("Первый")]);
        let second = PanelContent::new(vec![PanelEntry::current("Второй")]);
        runtime.show_overlay(&first);
        runtime.show_overlay(&second);
        assert_eq!(
            shown
                .lock()
                .unwrap()
                .last()
                .unwrap()
                .current()
                .unwrap()
                .text(),
            "Второй"
        );

        runtime.handle_pipeline(PipelineEvent::OcrResult {
            now_ms: 0,
            generation: 0,
            outcome: Ok(OcrOutcome::from_text("こんにちは世界です", 0.9, Language::Ja).unwrap()),
            duration_ms: 10,
        });
        runtime.tick();
        assert!(
            runtime
                .pipeline
                .as_ref()
                .unwrap()
                .diagnostics()
                .lines_recognized
                >= 1
        );

        runtime.poll_services();
        runtime.poll_services();
        assert_eq!(
            runtime
                .pipeline
                .as_ref()
                .unwrap()
                .diagnostics()
                .overlay_renders,
            0
        );
        runtime.poll_services();
        assert_eq!(
            runtime
                .pipeline
                .as_ref()
                .unwrap()
                .diagnostics()
                .overlay_renders,
            1
        );
    }

    #[test]
    fn runtime_routes_panels_translations_and_pause_through_fakes() {
        let (mut runtime, shown, hides) = test_runtime();
        let mut pipeline = Pipeline::new(PipelineConfig {
            settle_ms: 0,
            min_text_chars: 0,
            ..PipelineConfig::default()
        });
        let _ = pipeline.start();
        runtime.pipeline = Some(pipeline);
        runtime.pipeline_active = true;

        runtime.handle_pipeline(PipelineEvent::Frame {
            now_ms: 0,
            frame: frame(0),
        });
        runtime.handle_pipeline(PipelineEvent::OcrResult {
            now_ms: 0,
            generation: 1,
            outcome: Ok(OcrOutcome::from_text("こんにちは世界です", 0.9, Language::Ja).unwrap()),
            duration_ms: 10,
        });
        runtime.handle_pipeline(PipelineEvent::Tick { now_ms: 1 });

        let shown_panels = shown.lock().unwrap().clone();
        assert!(
            shown_panels
                .iter()
                .any(|panel| panel.current().is_some_and(|entry| entry.is_placeholder())),
            "the pending placeholder must reach the overlay: {shown_panels:?}"
        );

        let expected = "переведено こんにちは世界です";
        for _ in 0..400 {
            runtime.poll_services();
            if shown
                .lock()
                .unwrap()
                .last()
                .and_then(|panel| panel.current())
                .is_some_and(|entry| entry.text() == expected)
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            shown
                .lock()
                .unwrap()
                .last()
                .and_then(|panel| panel.current())
                .map(|entry| entry.text().to_owned()),
            Some(expected.to_owned()),
            "the translated panel must reach the overlay"
        );

        runtime.handle_pipeline(PipelineEvent::Pause { now_ms: 2 });
        assert!(*hides.lock().unwrap() >= 1);
        assert_eq!(
            runtime.pipeline.as_ref().unwrap().state(),
            PipelineState::Paused
        );
        assert_eq!(runtime.translation.as_ref().unwrap().in_flight(), 0);
    }

    #[test]
    fn applying_a_profile_switches_the_active_profile_and_reports_errors() {
        let (mut runtime, _shown, _hides) = test_runtime();
        let region = Region::new(0.2, 0.7, 0.6, 0.2).expect("region");
        runtime.controller.set_region(region).unwrap();
        runtime.controller.confirm_languages().unwrap();
        let slug = runtime.controller.create_profile("Game B").unwrap();
        assert_eq!(runtime.controller.active_profile_slug(), slug);

        runtime.apply_profile("default").unwrap();
        assert_eq!(
            runtime.controller.active_profile_slug(),
            DEFAULT_PROFILE_SLUG
        );
        assert_eq!(runtime.pipeline_config().target_language, "ru");

        let before = runtime.controller.active_profile_slug().to_owned();
        assert!(runtime.apply_profile("missing").is_err());
        assert_eq!(runtime.controller.active_profile_slug(), before);
        assert!(matches!(
            runtime.handle_control_sync(ControlCommand::Profile("missing".into())),
            ControlReply::Error(_)
        ));
    }

    #[test]
    fn pipeline_config_reads_the_minimum_text_setting() {
        let (mut runtime, _shown, _hides) = test_runtime();
        assert_eq!(runtime.pipeline_config().min_text_chars, 15);

        runtime
            .controller
            .update(|config| config.pipeline.min_text_chars = 7)
            .unwrap();
        assert_eq!(runtime.pipeline_config().min_text_chars, 7);
    }

    #[test]
    fn pipeline_config_applies_text_reveal_to_settle_waits() {
        let (mut runtime, _shown, _hides) = test_runtime();
        assert_eq!(runtime.pipeline_config().settle_ms, 500);
        assert_eq!(runtime.pipeline_config().growth_settle_ms, 1000);

        runtime
            .controller
            .update(|config| config.dialogue.text_reveal = TextRevealMode::Instant)
            .unwrap();
        assert_eq!(runtime.pipeline_config().settle_ms, 0);
        assert_eq!(runtime.pipeline_config().growth_settle_ms, 0);

        runtime
            .controller
            .update(|config| config.dialogue.text_reveal = TextRevealMode::Typewriter)
            .unwrap();
        assert_eq!(runtime.pipeline_config().settle_ms, 500);
        assert_eq!(runtime.pipeline_config().growth_settle_ms, 1000);
    }

    #[test]
    fn switching_profiles_applies_the_new_text_reveal_timing() {
        let (mut runtime, _shown, _hides) = test_runtime();
        assert_eq!(runtime.pipeline_config().settle_ms, 500);

        let slug = runtime.controller.create_profile("Instant game").unwrap();
        runtime
            .controller
            .update(|config| config.dialogue.text_reveal = TextRevealMode::Instant)
            .unwrap();
        assert_eq!(runtime.pipeline_config().settle_ms, 0);

        runtime.apply_profile("default").unwrap();
        assert_eq!(runtime.pipeline_config().settle_ms, 500);

        runtime.apply_profile(&slug).unwrap();
        assert_eq!(runtime.pipeline_config().settle_ms, 0);
    }

    #[test]
    fn switching_to_a_profile_with_a_different_style_reloads_translation() {
        let (mut runtime, _shown, _hides) = test_runtime();
        runtime.controller.create_profile("Game B").unwrap();
        runtime
            .controller
            .update(|config| config.general.translation_style = TranslationStyle::Military)
            .unwrap();
        assert!(runtime.translation.is_some());

        runtime.apply_profile("default").unwrap();

        assert_eq!(
            runtime.pipeline_config().translation_style,
            TranslationStyle::Neutral
        );
        assert!(
            runtime.translation.is_none(),
            "a profile switch that changes the style must reload the translation client"
        );
    }

    #[test]
    fn a_style_change_reloads_translation_and_reaches_pipeline_config() {
        let (mut runtime, _shown, _hides) = test_runtime();
        assert_eq!(
            runtime.pipeline_config().translation_style,
            TranslationStyle::Neutral
        );
        assert!(runtime.translation.is_some());

        // Simulate the settings window writing the profile while the runtime
        // still holds the previous in-memory configuration.
        let path = runtime.controller.path().to_path_buf();
        let mut external = SettingsController::load(&path);
        external
            .update(|config| config.general.translation_style = TranslationStyle::Military)
            .unwrap();

        runtime.on_settings_changed();

        assert_eq!(
            runtime.pipeline_config().translation_style,
            TranslationStyle::Military
        );
        assert!(
            runtime.translation.is_none(),
            "a style change is part of the prompt and must reload the translation client"
        );
    }

    #[test]
    fn picker_confirmation_saves_the_region_and_bumps_the_revision() {
        let (mut runtime, _shown, _hides) = test_runtime();
        let region = Region::new(0.2, 0.7, 0.6, 0.2).expect("region");
        runtime.picker = Some(fake_picker(Some(Ok(PickerOutcome::Confirmed(region)))));

        runtime.poll_picker();

        assert!(runtime.picker.is_none());
        assert_eq!(runtime.controller.config().region, region);
        assert!(runtime.controller.config().setup.region_confirmed);
        let state = runtime.picker_state.lock().unwrap().clone();
        assert!(!state.active);
        assert_eq!(state.revision, 1);
        assert_eq!(state.status.as_deref(), Some("Subtitle region saved"));
    }

    #[test]
    fn picker_cancel_keeps_the_region_and_the_revision() {
        let (mut runtime, _shown, _hides) = test_runtime();
        let previous = runtime.controller.config().region;
        runtime.picker = Some(fake_picker(Some(Ok(PickerOutcome::Cancelled))));

        runtime.poll_picker();

        assert!(runtime.picker.is_none());
        assert_eq!(runtime.controller.config().region, previous);
        assert!(!runtime.controller.config().setup.region_confirmed);
        let state = runtime.picker_state.lock().unwrap().clone();
        assert!(!state.active);
        assert_eq!(state.revision, 0);
        assert_eq!(state.status.as_deref(), Some("Region selection cancelled"));
    }

    #[test]
    fn picker_error_is_reported_without_saving() {
        let (mut runtime, _shown, _hides) = test_runtime();
        let previous = runtime.controller.config().region;
        runtime.picker = Some(fake_picker(Some(Err(PickerError::Unavailable(
            "layer-shell".into(),
        )))));

        runtime.poll_picker();

        assert!(runtime.picker.is_none());
        assert_eq!(runtime.controller.config().region, previous);
        assert!(!runtime.controller.config().setup.region_confirmed);
        let state = runtime.picker_state.lock().unwrap().clone();
        assert!(!state.active);
        assert_eq!(state.revision, 0);
        assert!(
            state
                .status
                .as_deref()
                .is_some_and(|status| status.contains("layer-shell"))
        );
    }

    #[test]
    fn duplicate_picker_start_is_ignored() {
        let (mut runtime, _shown, _hides) = test_runtime();
        runtime.picker = Some(fake_picker(None));
        mark_picker_active(&mut runtime.picker_state.lock().unwrap(), "already open");

        runtime.start_picker();

        let state = runtime.picker_state.lock().unwrap().clone();
        assert!(state.active);
        assert_eq!(state.status.as_deref(), Some("already open"));
    }

    #[test]
    fn picker_suppresses_and_restores_the_dialogue_panel() {
        let (mut runtime, shown, _hides) = test_runtime();
        runtime.picker = Some(fake_picker(Some(Ok(PickerOutcome::Cancelled))));
        let panel = PanelContent::new(vec![PanelEntry::current("subtitle")]);

        runtime.show_overlay(&panel);
        assert!(
            shown.lock().unwrap().is_empty(),
            "the overlay must stay hidden while picking"
        );

        runtime.poll_picker();

        assert_eq!(
            shown.lock().unwrap().last(),
            Some(&panel),
            "the active panel must return after the picker closes"
        );
    }

    #[test]
    fn only_a_different_explicit_monitor_is_a_target_change() {
        assert!(capture_target_changed(
            Some("DP-1"),
            Some("HDMI-A-1"),
            Some("DP-1")
        ));
        assert!(!capture_target_changed(
            Some("DP-1"),
            Some("DP-1"),
            Some("DP-1")
        ));
        assert!(!capture_target_changed(Some("DP-1"), None, Some("DP-1")));
        assert!(!capture_target_changed(
            None,
            Some("HDMI-A-1"),
            Some("HDMI-A-1")
        ));
        assert!(capture_target_changed(None, Some("HDMI-A-1"), None));
        assert!(capture_target_changed(None, Some("HDMI-A-1"), Some("DP-1")));
    }

    #[test]
    fn capture_plan_keeps_same_targets_and_forces_a_fresh_grant_for_changes() {
        assert_eq!(
            capture_plan(Some("HDMI-A-1"), Some("HDMI-A-1"), false, true, true),
            CapturePlan::AlreadyActive
        );
        assert_eq!(
            capture_plan(Some("HDMI-A-1"), Some("DP-1"), false, true, true),
            CapturePlan::StartFresh
        );
        assert_eq!(
            capture_plan(None, Some("DP-1"), false, true, true),
            CapturePlan::AlreadyActive
        );
        assert_eq!(
            capture_plan(Some("HDMI-A-1"), None, false, false, true),
            CapturePlan::StartWithToken
        );
        assert_eq!(
            capture_plan(Some("HDMI-A-1"), None, false, false, false),
            CapturePlan::StartFresh
        );
        assert_eq!(
            capture_plan(Some("HDMI-A-1"), None, true, false, false),
            CapturePlan::Starting
        );
    }

    #[test]
    fn a_previous_monitor_makes_the_stored_token_unusable() {
        assert!(token_target_mismatch(Some("HDMI-A-1"), Some("DP-1")));
        assert!(!token_target_mismatch(Some("HDMI-A-1"), Some("HDMI-A-1")));
        assert!(!token_target_mismatch(None, Some("DP-1")));
        assert!(!token_target_mismatch(Some("HDMI-A-1"), None));
    }

    #[test]
    fn a_fresh_capture_request_omits_the_previous_token() {
        let token = overglot_core::SecretString::new("old-token");
        let with_token =
            build_capture_request(4, Region::default(), Some("HDMI-A-1"), Some(token.expose()))
                .unwrap();
        assert_eq!(
            with_token
                .restore_token()
                .map(overglot_core::SecretString::expose),
            Some("old-token")
        );

        let fresh = build_capture_request(4, Region::default(), Some("HDMI-A-1"), None).unwrap();
        assert!(fresh.restore_token().is_none());
        assert_eq!(fresh.output(), Some("HDMI-A-1"));
    }

    #[test]
    fn changing_the_monitor_stops_capture_hides_the_overlay_and_clears_the_grant() {
        let (mut runtime, _shown, hides) = test_runtime();
        runtime
            .controller
            .update(|config| config.capture.output = Some("DP-1".into()))
            .unwrap();
        set_grant(&mut runtime, "old-token");
        set_capture(&mut runtime, "DP-1");

        let path = runtime.controller.path().to_path_buf();
        let mut external = SettingsController::load(&path);
        external
            .update(|config| config.capture.output = Some("HDMI-A-1".into()))
            .unwrap();

        runtime.on_settings_changed();

        assert!(runtime.capture.is_none());
        assert!(runtime.capture_info.is_none());
        assert!(runtime.capture_output.is_none());
        assert!(runtime.controller.config().capture.restore_token.is_none());
        assert!(!runtime.capture_granted.load(Ordering::SeqCst));
        assert!(*hides.lock().unwrap() >= 1);
        assert!(runtime.status.label().contains("monitor"));
        assert!(runtime.status.label().contains("grant capture again"));

        // The incomplete setup must suppress the automatic capture path; the
        // user has to request the new grant explicitly.
        runtime.ensure_ready();
        assert!(runtime.capture.is_none());
        assert!(!runtime.capture_starting);
    }

    #[test]
    fn reselecting_the_same_monitor_keeps_capture_and_the_grant() {
        let (mut runtime, _shown, _hides) = test_runtime();
        runtime
            .controller
            .update(|config| config.capture.output = Some("DP-1".into()))
            .unwrap();
        set_grant(&mut runtime, "old-token");
        set_capture(&mut runtime, "DP-1");

        let path = runtime.controller.path().to_path_buf();
        let mut external = SettingsController::load(&path);
        external
            .update(|config| config.pipeline.settle_ms = 250)
            .unwrap();

        runtime.on_settings_changed();

        assert!(runtime.capture.is_some());
        assert_eq!(runtime.capture_output.as_deref(), Some("DP-1"));
        assert_eq!(
            runtime
                .controller
                .config()
                .capture
                .restore_token
                .as_ref()
                .map(overglot_core::SecretString::expose),
            Some("old-token")
        );
        assert!(runtime.capture_granted.load(Ordering::SeqCst));
    }

    #[test]
    fn selecting_auto_keeps_the_active_capture_and_grant() {
        let (mut runtime, _shown, _hides) = test_runtime();
        runtime
            .controller
            .update(|config| config.capture.output = Some("DP-1".into()))
            .unwrap();
        set_grant(&mut runtime, "old-token");
        set_capture(&mut runtime, "DP-1");

        let path = runtime.controller.path().to_path_buf();
        let mut external = SettingsController::load(&path);
        external
            .update(|config| config.capture.output = None)
            .unwrap();

        runtime.on_settings_changed();

        assert!(runtime.capture.is_some());
        assert_eq!(runtime.capture_output.as_deref(), Some("DP-1"));
        assert!(runtime.controller.config().capture.restore_token.is_some());
        assert!(runtime.capture_granted.load(Ordering::SeqCst));
    }

    #[test]
    fn stale_grant_and_wrong_output_errors_clear_the_grant() {
        for error in [
            CaptureError::RestoreTokenRejected,
            CaptureError::RestoreTimedOut,
            CaptureError::WrongOutput {
                captured: "DP-1".into(),
                expected: "HDMI-A-1".into(),
            },
        ] {
            let (mut runtime, _shown, _hides) = test_runtime();
            set_grant(&mut runtime, "old-token");
            runtime.capture_starting = true;

            let generation = runtime.capture_generation;
            runtime.on_capture_started(generation, Err(error));

            assert!(!runtime.capture_starting);
            assert!(runtime.capture.is_none());
            assert!(runtime.controller.config().capture.restore_token.is_none());
            assert!(!runtime.capture_granted.load(Ordering::SeqCst));
            assert!(runtime.status.label().contains("grant capture again"));
        }
    }
}
