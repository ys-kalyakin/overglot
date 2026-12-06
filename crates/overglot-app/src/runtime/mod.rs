use std::{
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use overglot_capture::{mapping::GeometryMapping, portal::CaptureCancel};
use overglot_core::{
    CaptureBackend, CaptureInfo, FrameSource, InPlaceContent, OverlayBackend, OverlayHandle,
    OverlayMode, PanelContent, RedactionRegistry, Wake,
};
use overglot_i18n::{Language, resolve};
use overglot_ocr::models::{ModelManager, ModelManifest, default_models_root};
use overglot_overlay::backend::LayerShellOverlayBackend;
#[cfg(test)]
use overglot_overlay::history::HistoryRequest;
use overglot_settings::{
    Config, ControlCommand, ControlReply, ControlServer, SettingsController, SetupFacts,
    default_translation_cache_path, resolve_credential, resolve_gigachat_credential,
};
use overglot_translation::cache::{
    DEFAULT_HOT_CAPACITY, FuzzyLookupConfig, PersistentCacheConfig, TranslationCache,
};
use tracing::{debug, error, info, warn};

use crate::history::HistoryBuffer;
use crate::kwin::{CaptureExclusionState, KwinCaptureExclusion};
use crate::ocr_service::OcrService;
use crate::overlay_positioner::{ActivePositioner, SharedPositionUiState, new_position_state};
use crate::pipeline::idle::IdleParams;
use crate::pipeline::state::{EngineSlot, Pipeline, PipelineConfig, PipelineEvent};
use crate::region_picker::{ActivePicker, SharedPickerUiState, new_picker_state};
use crate::translation_service::TranslationService;
use crate::tray::{TrayAction, TrayHandle, TrayStatus};

mod capture;
mod commands;
pub mod engines;
mod services;
#[cfg(test)]
mod test_support;

const MAX_WAIT: Duration = Duration::from_secs(2);

#[cfg(test)]
type HistoryStarter =
    Box<dyn Fn(HistoryRequest) -> Result<Box<dyn crate::history::ActiveHistoryReader>, String>>;

use capture::capture_target_changed;
use commands::{CommandSender, RuntimeCommand};

pub use commands::control_socket_path;

/// Whether the translation service must be rebuilt. Concurrency is applied
/// in place and intentionally excluded.
fn translation_engines_changed(old: &Config, new: &Config) -> bool {
    old.general.translation_style != new.general.translation_style
        || old.translation.engines != new.translation.engines
        || old.translation.openai != new.translation.openai
        || old.translation.gigachat != new.translation.gigachat
        || old.translation.ollama != new.translation.ollama
        || old.translation.deepl != new.translation.deepl
        || old.translation.google != new.translation.google
        || old.translation.bergamot != new.translation.bergamot
}

pub struct Runtime {
    commands: CommandSender,
    command_rx: Receiver<RuntimeCommand>,
    wake: Wake,
    wake_rx: Receiver<()>,
    controller: SettingsController,
    language: Language,
    redactions: RedactionRegistry,
    manager: Option<ModelManager>,
    bergamot_models: overglot_bergamot::BergamotModels,
    capture_granted: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    settings_child: Option<Child>,
    status_text: Arc<Mutex<String>>,
    tray: Option<TrayHandle>,
    overlay_backend: Box<dyn OverlayBackend>,
    overlay: Option<Box<dyn OverlayHandle>>,
    overlay_overlap: bool,
    overlay_capture_excluded: bool,
    pending_capture_gate: Option<(u64, Instant)>,
    picker: Option<Box<dyn ActivePicker>>,
    picker_state: SharedPickerUiState,
    positioner: Option<Box<dyn ActivePositioner>>,
    positioner_state: SharedPositionUiState,
    /// Bounded dialogue history retained for the in-game reader.
    history: HistoryBuffer,
    history_reader: Option<Box<dyn crate::history::ActiveHistoryReader>>,
    #[cfg(test)]
    history_starter: Option<HistoryStarter>,
    capture_exclusion: Option<KwinCaptureExclusion>,
    capture_exclusion_state: CaptureExclusionState,
    latest_panel: Option<PanelContent>,
    latest_in_place: Option<InPlaceContent>,
    overlay_mode: OverlayMode,
    capture_backend: Option<Box<dyn CaptureBackend>>,
    capture: Option<Box<dyn FrameSource>>,
    capture_info: Option<CaptureInfo>,
    /// The output reported by the portal, or the requested output when the
    /// portal omitted a mapping. This is the observed identity of the session.
    capture_output: Option<String>,
    /// The connector requested when the active attempt started.
    capture_requested_output: Option<String>,
    last_capture_output: Option<String>,
    mapping: Option<GeometryMapping>,
    capture_starting: bool,
    capture_cancel: Option<CaptureCancel>,
    capture_attempt_started_at: Option<Instant>,
    capture_connected_at: Option<Instant>,
    capture_last_frame_at: Option<Instant>,
    capture_generation: u64,
    capture_failed: bool,
    capture_reconnect_attempts: u8,
    capture_reconnect_due: Option<Instant>,
    capture_used_token: bool,
    capture_frames_seen: u64,
    #[cfg(test)]
    capture_starter: Option<capture::TestCaptureStarter>,
    #[cfg(test)]
    forwarded_frames: u64,
    #[cfg(test)]
    capture_exclusion_override: Option<Result<(), String>>,
    #[cfg(test)]
    capture_exclusion_ready_override: bool,
    /// Earliest time the capture poll may forward the next frame to the
    /// pipeline; the static-content idle mode stretches this interval.
    next_sample_due_ms: u64,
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
    /// Reachability of local engines, refreshed on the publish cadence.
    local_engines: engines::LocalEngineState,
    ollama_probe: engines::OllamaProbe,
    status: TrayStatus,
    last_tray_status: Option<TrayStatus>,
    started_at: Instant,
    last_setup_check: Instant,
    last_local_refresh: Instant,
    last_diagnostics_log: Instant,
    quit: bool,
    control_shutdown: Arc<AtomicBool>,
    control_thread: Option<JoinHandle<()>>,
}

impl Runtime {
    pub fn new(controller: SettingsController, redactions: RedactionRegistry) -> Self {
        let (wake, wake_rx) = Wake::channel();
        let (commands, command_rx) = mpsc::channel();
        let commands = CommandSender::new(commands, wake.clone());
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
        let language = resolve(controller.config().ui.language);
        let capture_granted = Arc::new(AtomicBool::new(
            controller.config().capture.restore_token.is_some(),
        ));
        if let Some(credential) =
            resolve_credential(controller.config().translation.openai.api_key.as_ref())
        {
            redactions.add_secret(credential.secret());
        }
        if let Some(key) = controller.config().translation.deepl.api_key.as_ref() {
            redactions.add_secret(key);
        }
        if let Some(token) = &controller.config().capture.restore_token {
            redactions.add_secret(token);
        }
        let mut overlay_backend = LayerShellOverlayBackend::new();
        overlay_backend.set_wake(wake.clone());
        let capture_exclusion_state = KwinCaptureExclusion::probe();
        if capture_exclusion_state.is_ready() {
            info!("KWin capture exclusion is available for overlapping overlay placement");
        } else {
            warn!(
                reason = capture_exclusion_state.message(),
                "KWin capture exclusion is unavailable; overlapping overlay placement will be refused"
            );
        }
        Self {
            commands,
            command_rx,
            wake: wake.clone(),
            wake_rx,
            controller,
            language,
            redactions,
            manager,
            bergamot_models: overglot_bergamot::BergamotModels::with_default_registry(
                overglot_bergamot::default_bergamot_root(),
            ),
            capture_granted,
            paused: Arc::new(AtomicBool::new(false)),
            settings_child: None,
            status_text: Arc::new(Mutex::new("idle".into())),
            tray: None,
            overlay_backend: Box::new(overlay_backend),
            overlay: None,
            overlay_overlap: false,
            overlay_capture_excluded: false,
            pending_capture_gate: None,
            picker: None,
            picker_state: new_picker_state(),
            positioner: None,
            positioner_state: new_position_state(),
            history: HistoryBuffer::default(),
            history_reader: None,
            #[cfg(test)]
            history_starter: None,
            capture_exclusion: None,
            capture_exclusion_state,
            latest_panel: None,
            latest_in_place: None,
            overlay_mode: OverlayMode::Panel,
            capture_backend: None,
            capture: None,
            capture_info: None,
            capture_output: None,
            capture_requested_output: None,
            last_capture_output: None,
            mapping: None,
            capture_starting: false,
            capture_cancel: None,
            capture_attempt_started_at: None,
            capture_connected_at: None,
            capture_last_frame_at: None,
            capture_generation: 0,
            capture_failed: false,
            capture_reconnect_attempts: 0,
            capture_reconnect_due: None,
            capture_used_token: false,
            capture_frames_seen: 0,
            #[cfg(test)]
            capture_starter: None,
            #[cfg(test)]
            forwarded_frames: 0,
            #[cfg(test)]
            capture_exclusion_override: None,
            #[cfg(test)]
            capture_exclusion_ready_override: false,
            next_sample_due_ms: 0,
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
            local_engines: engines::LocalEngineState::default(),
            ollama_probe: engines::OllamaProbe::with_wake(wake.clone()),
            status: TrayStatus::Idle,
            last_tray_status: None,
            started_at: Instant::now(),
            last_setup_check: Instant::now(),
            last_local_refresh: Instant::now() - engines::PROBE_INTERVAL,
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
            match self.wake_rx.recv_timeout(self.wait_duration()) {
                Ok(()) => {}
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            while let Ok(command) = self.command_rx.try_recv() {
                self.handle_command(command);
            }
            self.poll_services();
            self.poll_capture();
            self.poll_capture_reconnect();
            self.poll_capture_gate();
            self.check_capture_liveness();
            self.poll_picker();
            self.poll_positioner();
            self.poll_history();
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

    /// Sleep until the next timer or producer wake. Events wake the loop
    /// directly, so no short fixed cadence is needed to discover work.
    fn wait_duration(&self) -> Duration {
        let now = Instant::now();
        let mut wait = MAX_WAIT;
        let mut consider = |deadline: Instant| {
            wait = wait.min(deadline.saturating_duration_since(now));
        };

        if self.capture_forwarding() {
            consider(self.started_at + Duration::from_millis(self.next_sample_due_ms));
        }
        if self.pipeline_active
            && !self.paused.load(Ordering::SeqCst)
            && let Some(deadline) = self.pipeline.as_ref().and_then(Pipeline::next_deadline_ms)
        {
            consider(self.started_at + Duration::from_millis(deadline));
        }
        if let Some(deadline) = self.capture_wait_deadline() {
            consider(deadline);
        }
        if let Some((_, deadline)) = self.pending_capture_gate {
            consider(deadline);
        }
        consider(self.last_setup_check + Duration::from_secs(2));
        consider(self.last_local_refresh + engines::PROBE_INTERVAL);
        if self.pipeline.is_some() {
            consider(self.last_diagnostics_log + Duration::from_secs(2));
        }
        wait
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
            TrayAction::PositionOverlay => {
                let _ = self.start_positioner();
            }
            TrayAction::ShowHistory => {
                if let Err(error) = self.toggle_history() {
                    self.set_error(error);
                }
            }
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
            ControlCommand::Capture => {
                let _ = self.request_capture();
            }
            ControlCommand::Pause => self.pause(),
            ControlCommand::Resume => self.resume(),
            ControlCommand::PickRegion => self.start_picker(),
            ControlCommand::PositionOverlay => {
                let _ = self.start_positioner();
            }
            ControlCommand::History => {
                if let Err(error) = self.toggle_history() {
                    self.set_error(error);
                }
            }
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
            ControlCommand::Capture => ControlReply::Capture(self.request_capture()),
            ControlCommand::Resume => {
                self.resume();
                ControlReply::Ok
            }
            ControlCommand::PositionOverlay => match self.start_positioner() {
                Ok(()) => ControlReply::Ok,
                Err(error) => ControlReply::Error(error),
            },
            ControlCommand::History => match self.toggle_history() {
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
        let previous_profile = self.controller.active_profile_name().to_owned();
        let previous_style = self.controller.config().general.translation_style;
        self.controller
            .select_profile(name)
            .map_err(|error| error.to_string())?;
        if self.controller.active_profile_name() != previous_profile {
            self.clear_history();
        }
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
            // There is no pipeline to resume yet (setup is incomplete, a
            // service is loading, or capture is restarting). Clear the paused
            // status before trying to become ready; otherwise the settings
            // window keeps deriving "paused" from this stale label and the
            // resume action never returns to Pause.
            self.status = TrayStatus::Idle;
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
            credential_present: config.primary_engine_ready(),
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
        // Drop the old cache handle before a reload opens the same file.
        self.pipeline = None;
        self.destroy_overlay();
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
                let cache = TranslationCache::open(&path, PersistentCacheConfig::default())
                    .with_fuzzy_lookup(FuzzyLookupConfig::default());
                if let Some(error) = cache.persistence_error() {
                    warn!(%error, "translation cache persistence is degraded");
                }
                cache
            }
            None => {
                warn!("no XDG cache directory: translation cache will not persist");
                TranslationCache::new(DEFAULT_HOT_CAPACITY)
                    .with_fuzzy_lookup(FuzzyLookupConfig::default())
            }
        };
        let mut pipeline = Pipeline::with_cache(config, cache);
        let _ = pipeline.start();
        if let Ok(rect) = mapping.stream_rect(self.controller.config().region.clone())
            && !self.ocr_warmed
            && let Some(ocr) = &self.ocr
        {
            ocr.warmup(rect.width(), rect.height());
        }
        self.pipeline = Some(pipeline);
        self.pipeline_active = true;
        self.next_sample_due_ms = 0;
        self.calibration_error = None;
        self.status = TrayStatus::Capturing;
        info!("pipeline started");
    }

    fn pipeline_config(&self) -> PipelineConfig {
        let config = self.controller.config();
        let text_reveal = config.dialogue.text_reveal;
        let active_sample_ms = 1000 / u64::from(config.capture.fps.max(1));
        PipelineConfig {
            overlay_mode: config.overlay.mode,
            in_place_grouping: config.overlay.in_place_grouping,
            settle_ms: text_reveal.effective_settle_ms(config.pipeline.settle_ms),
            growth_settle_ms: text_reveal
                .effective_growth_settle_ms(config.pipeline.growth_settle_ms),
            similarity: config.pipeline.similarity,
            linger_ms: config.pipeline.linger_ms,
            previous_alpha: config.overlay.style.previous_alpha,
            min_text_chars: config.pipeline.min_text_chars,
            ocr_enhance_contrast: config.ocr.enhance_contrast,
            filter_patterns: config.pipeline.filter_patterns.clone(),
            context_lines: config.translation.openai.context_lines,
            min_context_chars: config.translation.openai.min_context_chars,
            target_language: config.general.target_language.clone(),
            game_notes: config.general.game_notes.clone(),
            translation_style: config.general.translation_style,
            engines: config
                .translation
                .engines
                .iter()
                .map(|kind| EngineSlot {
                    kind: *kind,
                    identity: config.translation.engine_identity(*kind, "", "", None),
                    model: config.translation.engine_model(*kind, None),
                })
                .collect(),
            bergamot_packages: engines::bergamot_package_ids(
                &self.bergamot_models,
                config.general.target_language.trim(),
            ),
            advance_mode: config.dialogue.advance_mode,
            min_visible_ms: config.dialogue.min_visible_ms,
            max_pending_lines: config.dialogue.max_pending_lines,
            history_slots: config.overlay.style.history_slots,
            slot_lines: config.overlay.style.slot_lines,
            placeholder: config.overlay.style.placeholder,
            max_in_flight: config.translation.max_in_flight,
            idle: IdleParams {
                enabled: config.dialogue.static_content_idle,
                enter_threshold: config.pipeline.idle_enter_threshold,
                unlock_threshold: config.pipeline.idle_unlock_threshold,
                text_similarity: config.pipeline.idle_text_similarity,
                passes: config.pipeline.idle_passes,
                min_idle_ms: config.pipeline.idle_min_ms,
                idle_sample_ms: config.pipeline.idle_sample_ms,
                deep_sample_ms: config.pipeline.idle_deep_sample_ms,
                burst_samples: config.pipeline.idle_burst_samples,
                active_sample_ms,
            },
        }
    }

    /// Rebuilds the local-engine reachability state from the active chain.
    fn refresh_local_engines(&mut self) {
        let config = self.controller.config();
        let ollama = config
            .translation
            .engines
            .contains(&overglot_core::EngineKind::Ollama)
            .then(|| self.ollama_probe.state(&config.translation.ollama.host));
        self.local_engines = engines::local_engine_state(
            &config.translation.engines,
            ollama,
            &self.bergamot_models,
            config.general.target_language.trim(),
        );
    }

    fn on_settings_changed(&mut self) {
        let reader_view = if self.history_reader.is_some() {
            self.latest_overlay()
        } else {
            None
        };
        if let Some(mut positioner) = self.positioner.take() {
            positioner.cancel();
            self.with_position_state(|state| {
                crate::overlay_positioner::mark_position_finished(
                    state,
                    false,
                    "Overlay positioning cancelled by a settings change",
                );
            });
        }
        let old = self.controller.config().clone();
        let previous_profile = self.controller.active_profile_name().to_owned();
        self.controller.reload();
        let new = self.controller.config().clone();
        if self.controller.active_profile_name() != previous_profile {
            self.clear_history();
        }
        self.language = resolve(new.ui.language);
        if let Some(tray) = &self.tray {
            tray.set_language(self.language);
        }
        if let Some(reader) = &mut self.history_reader {
            reader.update(self.history.entries(), self.language);
        }
        if let Some(credential) = resolve_credential(new.translation.openai.api_key.as_ref()) {
            self.redactions.add_secret(credential.secret());
        }
        if let Some(key) = new.translation.deepl.api_key.as_ref() {
            self.redactions.add_secret(key);
        }
        if let Some(credential) =
            resolve_gigachat_credential(new.translation.gigachat.auth_key.as_ref())
        {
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
            || old.ocr.threads != new.ocr.threads
            || old.ocr.det_limit_side_len != new.ocr.det_limit_side_len;
        let translation_changed = translation_engines_changed(&old, &new);
        if old.translation.max_in_flight != new.translation.max_in_flight
            && let Some(translation) = &mut self.translation
        {
            translation.set_max_in_flight(new.translation.max_in_flight);
        }
        let region_changed = old.region != new.region;
        let capture_changed =
            old.capture.fps != new.capture.fps || old.capture.backend != new.capture.backend;
        if (capture_changed || region_changed) && (self.capture.is_some() || self.capture_starting)
        {
            self.cancel_capture_reconnect();
            self.stop_capture_session();
            self.capture_failed = false;
            if region_changed {
                // The portal crop is fixed when the stream starts. Reuse the
                // stored grant so the picker does not ask for permission again.
                self.start_capture();
            }
        }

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
            && new.primary_engine_ready()
        {
            self.translation_failed = false;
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
        self.stop_capture_exclusion_if_unneeded();
        if self.history_reader.is_some()
            && self.latest_panel.is_none()
            && self.latest_in_place.is_none()
        {
            self.store_latest_overlay(reader_view);
        }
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
        if self.last_local_refresh.elapsed() >= engines::PROBE_INTERVAL {
            self.last_local_refresh = Instant::now();
            self.refresh_local_engines();
            let local = &self.local_engines;
            if local.ollama.is_some() || !local.bergamot_plans.is_empty() {
                debug!(
                    ollama = ?local.ollama,
                    bergamot = ?local.bergamot_plans,
                    "local engine state"
                );
            }
        }
        if self.last_diagnostics_log.elapsed() >= Duration::from_secs(2)
            && let Some(pipeline) = &self.pipeline
        {
            self.last_diagnostics_log = Instant::now();
            let diagnostics = pipeline.diagnostics();
            debug!(
                recognized = diagnostics.lines_recognized,
                translated = diagnostics.lines_translated,
                displayed = diagnostics.lines_displayed,
                context_echo = diagnostics.context_echo_dropped,
                served_by = ?diagnostics.served_by,
                fallback_attempts = diagnostics.fallback_attempts,
                fallback_served = diagnostics.fallback_served,
                engine_failures = ?diagnostics.engine_failures,
                queue = diagnostics.display_queue_depth,
                drops = diagnostics.display_drops,
                short = diagnostics.short_text_ignored,
                non_dialogue = diagnostics.non_dialogue_ignored,
                duplicates = diagnostics.duplicate_lines_suppressed,
                transient = diagnostics.transient_lines_dropped,
                truncated = diagnostics.truncated_variants_suppressed,
                phrase = diagnostics.phrase_variants_suppressed,
                in_place_variants = diagnostics.in_place_variants_matched,
                multiline_blocks = diagnostics.multiline_blocks,
                fragments_merged = diagnostics.line_fragments_merged,
                fragments_unmatched = diagnostics.line_fragments_unmatched,
                last_skip = ?diagnostics.last_skip_reason,
                idle_locked = diagnostics.idle_lock_active,
                idle_enters = diagnostics.idle_lock_enters,
                idle_exits = diagnostics.idle_lock_exits,
                idle_ms = diagnostics.idle_time_ms,
                cadence_transitions = diagnostics.cadence_transitions,
                fast_bursts = diagnostics.fast_bursts,
                frames_seen = diagnostics.frames_seen,
                frames_unchanged = diagnostics.frames_skipped_unchanged,
                frames_paused = diagnostics.frames_skipped_paused,
                frames_ocr_busy = diagnostics.frames_skipped_ocr_busy,
                frames_idle = diagnostics.frames_skipped_idle,
                ocr_total_ms = diagnostics.ocr_total_ms,
                ocr_runs = diagnostics.ocr_runs,
                ocr_avg_ms = diagnostics.average_ocr_ms(),
                ocr_dispatched = diagnostics.ocr_dispatched,
                ocr_skipped_stable = diagnostics.ocr_skipped_stable,
                ocr_skipped_no_text = diagnostics.ocr_skipped_no_text,
                ocr_deferred_busy = diagnostics.ocr_deferred_busy,
                ocr_cropped_runs = diagnostics.ocr_cropped_runs,
                ocr_full_runs = diagnostics.ocr_full_runs,
                ocr_crop_edge_retries = diagnostics.ocr_crop_edge_retries,
                ocr_roi_height = diagnostics.ocr_last_roi_height,
                ocr_mode = diagnostics.ocr_mode.as_str(),
                ocr_interval_avg_ms = diagnostics.average_ocr_interval_ms(),
                ocr_interval_p95_ms = diagnostics.ocr_interval_p95_ms(),
                translation_total_ms = diagnostics.translation_total_ms,
                translation_requests = diagnostics.translation_requests,
                cache_hits = diagnostics.cache_hits,
                fuzzy_cache_hits = diagnostics.fuzzy_cache_hits,
                fuzzy_cache_misses = diagnostics.fuzzy_cache_misses,
                last_fuzzy_similarity = diagnostics.last_fuzzy_similarity,
                translation_timeouts = diagnostics.translation_timeouts,
                translation_avg_ms = diagnostics.average_translation_ms(),
                translation_ttft_total_ms = diagnostics.translation_ttft_total_ms,
                translation_ttft_samples = diagnostics.translation_ttft_samples,
                translation_ttft_avg_ms = diagnostics.average_translation_ttft_ms(),
                overlay_total_ms = diagnostics.overlay_total_ms,
                overlay_renders = diagnostics.overlay_renders,
                overlay_avg_ms = diagnostics.average_overlay_ms(),
                sample_interval_ms = pipeline.ocr_probe_interval_ms(),
                "pipeline diagnostics"
            );
        }
        let text = self.status.code();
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
                tray.set_language(self.language);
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
        if let Some(mut positioner) = self.positioner.take() {
            positioner.cancel();
        }
        self.clear_history();
        self.capture_exclusion = None;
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
        self.capture_requested_output = None;
        self.capture_cancel = None;
        self.capture_starting = false;
        self.capture_attempt_started_at = None;
        self.capture_connected_at = None;
        self.capture_last_frame_at = None;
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

#[cfg(test)]
mod tests {
    use overglot_core::{HistoryEntry, Region, TextRevealMode, TranslationStyle};
    use overglot_i18n::Language;
    use overglot_settings::{
        CaptureReply, ControlCommand, ControlReply, DEFAULT_PROFILE_SLUG, SettingsController,
    };

    use super::{MAX_WAIT, translation_engines_changed};
    use crate::pipeline::state::{Pipeline, PipelineConfig, PipelineEvent};
    use crate::runtime::Runtime;
    use crate::runtime::RuntimeCommand;
    use crate::runtime::engines;
    use crate::runtime::test_support::{HideCount, ShownPanels, frame, set_capture, test_runtime};
    use crate::tray::{TrayAction, TrayStatus};

    #[test]
    fn commands_publish_then_wake_the_runtime() {
        let (runtime, _shown, _hides) = test_runtime();

        runtime
            .commands
            .send(RuntimeCommand::Tray(TrayAction::Pause))
            .unwrap();

        assert!(matches!(
            runtime.command_rx.try_recv(),
            Ok(RuntimeCommand::Tray(TrayAction::Pause))
        ));
        runtime
            .wake_rx
            .recv_timeout(std::time::Duration::from_secs(1))
            .expect("a command must wake the runtime");
    }

    #[test]
    fn a_service_signal_wakes_the_runtime_wait() {
        let (runtime, _shown, _hides) = test_runtime();
        let wake = runtime.wake.clone();
        let producer = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            wake.wake();
        });

        let started = std::time::Instant::now();
        runtime
            .wake_rx
            .recv_timeout(MAX_WAIT)
            .expect("a producer must wake the runtime");
        producer.join().unwrap();
        assert!(
            started.elapsed() < std::time::Duration::from_secs(1),
            "the runtime waited for the full timeout"
        );
    }

    #[test]
    fn a_gigachat_setting_change_rebuilds_translation_engines() {
        let old = overglot_settings::Config::default();
        let mut new = old.clone();
        new.translation.gigachat.model = "GigaChat-3-Lightning".into();

        assert!(translation_engines_changed(&old, &new));
    }

    #[test]
    fn a_concurrency_change_does_not_rebuild_translation_engines() {
        let old = overglot_settings::Config::default();
        let mut new = old.clone();
        new.translation.max_in_flight = 5;

        assert!(!translation_engines_changed(&old, &new));
    }

    #[test]
    fn history_survives_pause_and_settings_changes_and_clears_on_profile_switch() {
        let (mut runtime, _shown, _hides) = test_runtime();
        runtime.history.displayed(1, HistoryEntry::pending("one"));

        runtime.pause();
        runtime.resume();
        runtime.on_settings_changed();
        assert_eq!(runtime.history.len(), 1, "pause and settings keep history");

        runtime.apply_profile("default").unwrap();
        assert_eq!(
            runtime.history.len(),
            1,
            "an unchanged profile keeps history"
        );

        runtime.controller.create_profile("Game B").unwrap();
        runtime.history.displayed(2, HistoryEntry::pending("two"));
        runtime.apply_profile("default").unwrap();
        assert!(
            runtime.history.is_empty(),
            "a profile switch clears history"
        );
    }

    #[test]
    fn an_external_profile_change_clears_history() {
        let (mut runtime, _shown, _hides) = test_runtime();
        runtime.history.displayed(1, HistoryEntry::pending("one"));

        let path = runtime.controller.path().to_owned();
        let mut external = SettingsController::load(&path);
        external.create_profile("External").unwrap();
        runtime.on_settings_changed();

        assert!(runtime.history.is_empty());
    }

    #[test]
    fn shutdown_clears_history() {
        let (mut runtime, _shown, _hides) = test_runtime();
        runtime.history.displayed(1, HistoryEntry::pending("one"));

        runtime.shutdown();

        assert!(runtime.history.is_empty());
    }

    #[test]
    fn a_failed_ocr_load_leaves_ocr_unavailable_and_reports_the_error() {
        use overglot_core::OcrError;

        let (mut runtime, _shown, _hides) = test_runtime();
        runtime.on_ocr_loaded(Err(OcrError::ModelUnavailable(
            "OCR model verification failed: checksum mismatch".into(),
        )));

        assert!(runtime.ocr.is_none());
        assert!(runtime.ocr_failed);
        assert!(!runtime.ocr_loading);
        assert!(matches!(
            &runtime.status,
            TrayStatus::Error(message) if message.contains("checksum mismatch")
        ));
    }

    #[test]
    fn language_changes_update_an_open_history_reader() {
        use overglot_i18n::UiLanguage;

        use crate::runtime::test_support::fake_history_reader;

        let (mut runtime, _shown, _hides) = test_runtime();
        let (reader, updates, _cancels, _results) = fake_history_reader();
        runtime.history_reader = Some(reader);
        runtime.history.displayed(1, HistoryEntry::pending("one"));

        runtime.on_settings_changed();
        assert_eq!(updates.lock().unwrap().last().unwrap().1, Language::Russian);

        runtime
            .controller
            .update(|config| config.ui.language = UiLanguage::English)
            .unwrap();
        runtime.on_settings_changed();
        assert_eq!(updates.lock().unwrap().last().unwrap().1, Language::English);
    }

    #[test]
    fn a_profile_switch_closes_an_open_history_reader() {
        use crate::runtime::test_support::fake_history_reader;

        let (mut runtime, _shown, _hides) = test_runtime();
        let (reader, _updates, cancels, _results) = fake_history_reader();
        runtime.history_reader = Some(reader);

        let path = runtime.controller.path().to_owned();
        let mut external = SettingsController::load(&path);
        external.create_profile("Other").unwrap();
        runtime.on_settings_changed();

        assert!(runtime.history_reader.is_none());
        assert_eq!(*cancels.lock().unwrap(), 1);
    }

    #[test]
    fn a_history_control_request_closes_an_open_reader() {
        use crate::runtime::test_support::fake_history_reader;

        let (mut runtime, _shown, _hides) = test_runtime();
        let (reader, _updates, cancels, _results) = fake_history_reader();
        runtime.history_reader = Some(reader);

        assert!(matches!(
            runtime.handle_control_sync(ControlCommand::History),
            ControlReply::Ok
        ));
        assert!(runtime.history_reader.is_none());
        assert_eq!(*cancels.lock().unwrap(), 1);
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
    fn switching_profiles_recreates_the_overlay_with_the_new_position() {
        use overglot_core::{
            ManualPosition, OverlayPlacement, OverlayPosition, PanelContent, PanelEntry,
        };

        let (mut runtime, _shown, _hides, requests) =
            crate::runtime::test_support::test_runtime_with_recorded_requests();
        runtime.mapping = Some(crate::runtime::test_support::test_mapping());
        runtime
            .controller
            .set_overlay_position(OverlayPosition {
                placement: OverlayPlacement::Manual,
                gap_px: 24,
                manual: Some(ManualPosition { x: 400, y: 600 }),
            })
            .unwrap();
        let gta = runtime.controller.create_profile("GTA").unwrap();
        runtime
            .controller
            .set_overlay_position(OverlayPosition {
                placement: OverlayPlacement::Above,
                gap_px: 24,
                manual: None,
            })
            .unwrap();
        runtime
            .controller
            .select_profile(DEFAULT_PROFILE_SLUG)
            .unwrap();
        runtime.destroy_overlay();

        let panel = PanelContent::new(vec![PanelEntry::current("hello")]);
        runtime.show_overlay(&panel);
        runtime.apply_profile(&gta).unwrap();
        runtime.show_overlay(&panel);

        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].position().placement, OverlayPlacement::Manual);
        assert_eq!(requests[1].position().placement, OverlayPlacement::Above);
    }

    #[test]
    fn a_synchronous_capture_request_reports_the_runtime_outcome() {
        let (mut runtime, _shown, _hides) = test_runtime();
        set_capture(&mut runtime, "DP-1");
        runtime.capture_connected_at = Some(std::time::Instant::now());
        runtime.capture_last_frame_at = Some(std::time::Instant::now());

        assert_eq!(
            runtime.handle_control_sync(ControlCommand::Capture),
            ControlReply::Capture(CaptureReply::AlreadyActive)
        );
    }

    #[test]
    fn resume_clears_a_paused_status_when_the_pipeline_is_not_running() {
        let (mut runtime, _shown, _hides) = test_runtime();
        runtime.pause();
        assert_eq!(runtime.status.label(runtime.language), "Пауза");

        runtime.resume();

        assert!(!runtime.paused.load(std::sync::atomic::Ordering::SeqCst));
        assert_ne!(
            runtime.status.code(),
            "paused",
            "the settings UI derives the paused button from this code"
        );
    }

    #[test]
    fn settings_changed_resolves_the_interface_language() {
        use overglot_settings::UiLanguage;

        let (mut runtime, _shown, _hides) = test_runtime();
        assert_eq!(runtime.language, Language::Russian);

        let path = runtime.controller.path().to_path_buf();
        let mut external = SettingsController::load(&path);
        external
            .update(|config| config.ui.language = UiLanguage::English)
            .unwrap();

        runtime.on_settings_changed();
        assert_eq!(runtime.language, Language::English);
    }

    #[test]
    fn language_changes_keep_the_stable_status_code() {
        use overglot_settings::UiLanguage;

        let (mut runtime, _shown, _hides) = test_runtime();
        runtime.status = TrayStatus::Capturing;
        let code = runtime.status.code();

        runtime
            .controller
            .update(|config| config.ui.language = UiLanguage::English)
            .unwrap();
        runtime.on_settings_changed();

        assert_eq!(runtime.language, Language::English);
        assert_eq!(runtime.status.code(), code);
        assert_eq!(runtime.status.label(runtime.language), "Capturing");
    }

    #[test]
    fn pipeline_config_reads_the_ocr_contrast_setting() {
        let (mut runtime, _shown, _hides) = test_runtime();
        assert!(!runtime.pipeline_config().ocr_enhance_contrast);
        runtime
            .controller
            .update(|config| config.ocr.enhance_contrast = true)
            .unwrap();
        assert!(runtime.pipeline_config().ocr_enhance_contrast);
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
    fn pipeline_config_reads_the_active_profile_filter_patterns() {
        let (mut runtime, _shown, _hides) = test_runtime();
        assert!(runtime.pipeline_config().filter_patterns.is_empty());

        runtime
            .controller
            .update(|config| {
                config.pipeline.filter_patterns = vec![r"(?i)\b[A-Z]{2}\s?\d{4}\b".into()]
            })
            .unwrap();
        assert_eq!(
            runtime.pipeline_config().filter_patterns,
            vec![r"(?i)\b[A-Z]{2}\s?\d{4}\b"]
        );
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
    fn pipeline_config_maps_the_idle_settings() {
        let (mut runtime, _shown, _hides) = test_runtime();
        let idle = runtime.pipeline_config().idle;
        assert!(idle.enabled);
        assert_eq!(idle.enter_threshold, 0.01);
        assert_eq!(idle.unlock_threshold, 0.02);
        assert_eq!(idle.text_similarity, 0.95);
        assert_eq!(idle.passes, 3);
        assert_eq!(idle.min_idle_ms, 250);
        assert_eq!(idle.idle_sample_ms, 1500);
        assert_eq!(idle.deep_sample_ms, 6000);
        assert_eq!(idle.burst_samples, 8);
        // The active interval derives from the capture fps.
        runtime
            .controller
            .update(|config| config.capture.fps = 5)
            .unwrap();
        assert_eq!(runtime.pipeline_config().idle.active_sample_ms, 200);

        runtime
            .controller
            .update(|config| {
                config.dialogue.static_content_idle = true;
                config.pipeline.idle_passes = 5;
                config.pipeline.idle_enter_threshold = 0.01;
                config.pipeline.idle_unlock_threshold = 0.03;
            })
            .unwrap();
        let idle = runtime.pipeline_config().idle;
        assert!(idle.enabled);
        assert_eq!(idle.passes, 5);
        assert_eq!(idle.enter_threshold, 0.01);
    }

    #[test]
    fn switching_profiles_applies_the_idle_mode_toggle() {
        let (mut runtime, _shown, _hides) = test_runtime();
        assert!(runtime.pipeline_config().idle.enabled);

        let slug = runtime.controller.create_profile("Idle game").unwrap();
        runtime
            .controller
            .update(|config| config.dialogue.static_content_idle = false)
            .unwrap();
        assert!(!runtime.pipeline_config().idle.enabled);

        runtime.apply_profile("default").unwrap();
        assert!(runtime.pipeline_config().idle.enabled);

        runtime.apply_profile(&slug).unwrap();
        assert!(!runtime.pipeline_config().idle.enabled);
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
    fn pipeline_config_builds_engine_slots_for_the_chain() {
        let (mut runtime, _shown, _hides) = test_runtime();
        let config = runtime.pipeline_config();
        assert_eq!(config.engines.len(), 1);
        assert_eq!(config.engines[0].kind, overglot_core::EngineKind::OpenAi);
        assert_eq!(config.engines[0].identity, "deepseek");
        assert_eq!(config.engines[0].model, "deepseek-flash");

        runtime
            .controller
            .update(|config| {
                config.translation.engines = vec![
                    overglot_core::EngineKind::Ollama,
                    overglot_core::EngineKind::Deepl,
                    overglot_core::EngineKind::Google,
                ];
                config.translation.ollama.model = "qwen2.5:3b".into();
            })
            .unwrap();
        let config = runtime.pipeline_config();
        assert_eq!(
            config.engines[0].identity,
            "ollama:http://127.0.0.1:11434:qwen2.5:3b"
        );
        assert_eq!(config.engines[0].model, "qwen2.5:3b");
        assert_eq!(config.engines[1].kind, overglot_core::EngineKind::Deepl);
        assert_eq!(config.engines[1].identity, "deepl");
        assert_eq!(config.engines[1].model, "");
        assert_eq!(config.engines[2].identity, "google");
    }

    #[test]
    fn switching_the_engine_chain_reloads_translation() {
        let (mut runtime, _shown, _hides) = test_runtime();
        assert!(runtime.translation.is_some());

        // Simulate the settings window writing the chain while the runtime
        // still holds the previous in-memory configuration.
        let path = runtime.controller.path().to_path_buf();
        let mut external = SettingsController::load(&path);
        external
            .update(|config| {
                config.translation.engines = vec![overglot_core::EngineKind::Google];
            })
            .unwrap();

        runtime.on_settings_changed();

        assert!(
            runtime.translation.is_none(),
            "an engine switch must rebuild the translation chain"
        );
        assert_eq!(
            runtime.pipeline_config().engines[0].kind,
            overglot_core::EngineKind::Google
        );
    }

    #[test]
    fn the_primary_engine_credential_gates_setup() {
        let (mut runtime, _shown, _hides) = test_runtime();
        // The default openai engine requires a key and the test config has
        // none: setup is gated.
        assert!(!runtime.setup_facts().credential_present);

        // Google as primary needs no credential at all.
        runtime
            .controller
            .update(|config| {
                config.translation.engines = vec![overglot_core::EngineKind::Google];
            })
            .unwrap();
        assert!(runtime.setup_facts().credential_present);

        // DeepL as primary needs its own key.
        runtime
            .controller
            .update(|config| {
                config.translation.engines = vec![overglot_core::EngineKind::Deepl];
                config.translation.deepl.api_key = None;
            })
            .unwrap();
        assert!(!runtime.setup_facts().credential_present);

        runtime
            .controller
            .update(|config| {
                config.translation.deepl.api_key = Some("test-key".into());
            })
            .unwrap();
        assert!(runtime.setup_facts().credential_present);
    }

    #[test]
    fn local_engine_probe_never_blocks_without_a_pipeline() {
        use crate::runtime::engines::{EngineHealth, PROBE_INTERVAL};

        let (mut runtime, _shown, _hides) = test_runtime();
        runtime.pipeline = None;
        runtime.pipeline_active = false;
        runtime.ollama_probe =
            crate::runtime::engines::OllamaProbe::with_interval(std::time::Duration::ZERO);
        runtime
            .controller
            .update(|config| {
                config.translation.engines = vec![overglot_core::EngineKind::Ollama];
                config.translation.ollama.model = "qwen".into();
                config.translation.ollama.host = "http://127.0.0.1:1".into();
            })
            .unwrap();
        runtime.last_local_refresh = std::time::Instant::now() - PROBE_INTERVAL;

        let started = std::time::Instant::now();
        runtime.publish_status();
        assert!(
            started.elapsed() < std::time::Duration::from_millis(200),
            "the runtime loop waited for the Ollama probe"
        );

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            runtime.publish_status();
            if matches!(
                runtime.local_engines.ollama,
                Some(EngineHealth::Unreachable(_))
            ) {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the background probe never reported the unreachable host"
            );
            runtime.last_local_refresh = std::time::Instant::now() - PROBE_INTERVAL;
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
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

    fn wait_runtime() -> (Runtime, ShownPanels, HideCount) {
        let (mut runtime, shown, hides) = test_runtime();
        let now = std::time::Instant::now();
        runtime.last_setup_check = now;
        runtime.last_local_refresh = now;
        runtime.last_diagnostics_log = now;
        (runtime, shown, hides)
    }

    fn assert_wait_between(runtime: &Runtime, min: u64, max: u64) {
        let wait = runtime.wait_duration().as_millis() as u64;
        assert!(
            (min..=max).contains(&wait),
            "wait {wait}ms is outside {min}..={max}ms"
        );
    }

    #[test]
    fn wait_duration_sleeps_when_nothing_is_pending() {
        let (runtime, _shown, _hides) = wait_runtime();
        assert_wait_between(&runtime, 1_900, 2_000);

        runtime
            .paused
            .store(true, std::sync::atomic::Ordering::SeqCst);
        assert_wait_between(&runtime, 1_900, 2_000);
    }

    #[test]
    fn wait_duration_uses_the_next_sample_and_pipeline_deadlines() {
        let (mut runtime, _shown, _hides) = wait_runtime();
        set_capture(&mut runtime, "HDMI-A-1");
        runtime.pipeline_active = true;
        runtime.next_sample_due_ms = runtime.now_ms();
        assert_wait_between(&runtime, 0, 5);

        runtime.next_sample_due_ms = runtime.now_ms().saturating_add(10_000);
        let now = runtime.now_ms();
        let mut pipeline = Pipeline::new(PipelineConfig {
            settle_ms: 500,
            ..Default::default()
        });
        let _ = pipeline.start();
        let _ = pipeline.handle(PipelineEvent::Frame {
            now_ms: now,
            frame: frame(1),
        });
        let _ = pipeline.handle(PipelineEvent::OcrResult {
            now_ms: now,
            generation: 1,
            outcome: Ok(overglot_core::OcrOutcome::Text {
                text: "Hello there, friend.".into(),
                confidence: 0.9,
                language: overglot_core::Language::En,
                blocks: Vec::new(),
            }),
            duration_ms: 5,
        });
        runtime.pipeline = Some(pipeline);
        assert_wait_between(&runtime, 400, 600);
    }

    #[test]
    fn stopping_the_idle_pipeline_releases_the_previous_pipeline() {
        let (mut runtime, _shown, _hides) = test_runtime();
        runtime.pipeline = Some(Pipeline::new(PipelineConfig::default()));
        runtime.pipeline_active = true;

        runtime.stop_idle_pipeline();

        assert!(!runtime.pipeline_active);
        assert!(
            runtime.pipeline.is_none(),
            "the stopped pipeline would keep the translation cache locked"
        );
    }

    #[test]
    fn stopping_capture_releases_the_previous_pipeline() {
        let (mut runtime, _shown, _hides) = test_runtime();
        set_capture(&mut runtime, "DP-1");
        runtime.pipeline = Some(Pipeline::new(PipelineConfig::default()));
        runtime.pipeline_active = true;

        runtime.stop_capture_session();

        assert!(!runtime.pipeline_active);
        assert!(
            runtime.pipeline.is_none(),
            "the stopped pipeline would keep the translation cache locked"
        );
    }

    #[test]
    fn wait_duration_covers_capture_and_housekeeping_deadlines() {
        let (mut runtime, _shown, _hides) = wait_runtime();
        set_capture(&mut runtime, "HDMI-A-1");
        runtime.capture_last_frame_at = Some(
            std::time::Instant::now() - std::time::Duration::from_secs(10)
                + std::time::Duration::from_millis(500),
        );
        assert_wait_between(&runtime, 400, 600);

        runtime.capture_last_frame_at = None;
        runtime.capture_connected_at = Some(
            std::time::Instant::now() - std::time::Duration::from_secs(10)
                + std::time::Duration::from_millis(500),
        );
        assert_wait_between(&runtime, 400, 600);

        runtime.capture_starting = true;
        runtime.capture_attempt_started_at =
            Some(std::time::Instant::now() - std::time::Duration::from_secs(3_600));
        runtime.capture_connected_at = None;
        assert_wait_between(&runtime, 0, 5);

        runtime.capture_starting = false;
        runtime.capture_attempt_started_at = None;
        runtime.pending_capture_gate = Some((
            0,
            std::time::Instant::now() + std::time::Duration::from_millis(500),
        ));
        assert_wait_between(&runtime, 400, 600);

        runtime.pending_capture_gate = None;
        runtime.last_setup_check =
            std::time::Instant::now() - std::time::Duration::from_millis(1_500);
        assert_wait_between(&runtime, 400, 600);

        runtime.last_setup_check = std::time::Instant::now();
        runtime.last_local_refresh = std::time::Instant::now() - engines::PROBE_INTERVAL
            + std::time::Duration::from_millis(500);
        assert_wait_between(&runtime, 400, 600);

        runtime.last_local_refresh = std::time::Instant::now();
        runtime.pipeline = Some(Pipeline::new(PipelineConfig::default()));
        runtime.last_diagnostics_log =
            std::time::Instant::now() - std::time::Duration::from_millis(1_500);
        assert_wait_between(&runtime, 400, 600);
    }
}
