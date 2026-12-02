use std::{
    sync::{Arc, atomic::Ordering},
    thread,
    time::{Duration, Instant},
};

use overglot_bergamot::{
    BergamotModels, BergamotSidecar, BergamotTranslator, SidecarConfig, default_bergamot_root,
};
use overglot_core::{
    EngineKind, InPlaceContent, OcrError, OverlayEvent, OverlayHandle, OverlayMode, OverlayRequest,
    PanelContent, Translator,
};
use overglot_ocr::engine::PpOcrV6Config;
use overglot_ocr::engine::PpOcrV6Engine;
use overglot_ocr::lexicon;
use overglot_ocr::lexicon_install::{LexiconInstaller, LexiconManifest, default_lexicon_root};
use overglot_ocr::models::ModelManager;
use overglot_settings::{ProviderPreset, resolve_credential, resolve_gigachat_credential};
use overglot_translation::{
    client::{OpenAiClient, OpenAiClientConfig, OpenAiPreset},
    deepl::{DeeplClient, DeeplTranslator},
    gigachat::{GigaChatClient, GigaChatClientConfig, GigaChatTranslator},
    google::{GoogleClient, GoogleTranslator},
    ollama::{OllamaClient, OllamaClientConfig, OllamaTranslator},
    prompt::PromptBuilder,
    translator::{FailedEngine, OpenAiTranslator},
};
use tracing::{debug, info, warn};

use super::Runtime;
use super::commands::RuntimeCommand;
use crate::kwin::KwinCaptureExclusion;
use crate::ocr_service::{OcrEvent, OcrService};
use crate::pipeline::state::{HistoryEvent, PipelineAction, PipelineEvent};
use crate::translation_service::{TranslationEvent, TranslationService, WarmupClient};

pub(super) enum LatestOverlay {
    Panel(PanelContent),
    InPlace(InPlaceContent),
}

enum OverlayView<'a> {
    Panel(&'a PanelContent),
    InPlace(&'a InPlaceContent),
}

impl OverlayView<'_> {
    fn mode(&self) -> OverlayMode {
        match self {
            Self::Panel(_) => OverlayMode::Panel,
            Self::InPlace(_) => OverlayMode::InPlace,
        }
    }
}

fn show_view_on(
    overlay: &mut dyn OverlayHandle,
    view: &OverlayView<'_>,
) -> Result<(), overglot_core::OverlayError> {
    match view {
        OverlayView::Panel(panel) => overlay.show(panel),
        OverlayView::InPlace(content) => overlay.show_in_place(content),
    }
}

fn verify_ocr_models(manager: &ModelManager) -> Result<(), OcrError> {
    manager.verify().map_err(|error| {
        OcrError::ModelUnavailable(format!("OCR model verification failed: {error}"))
    })
}

impl Runtime {
    pub(super) fn load_ocr(&mut self) {
        let Some(manager) = self.manager.clone() else {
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
            det_limit_side_len: config.ocr.det_limit_side_len,
            ..PpOcrV6Config::default()
        };
        let commands = self.commands.clone();
        let wake = self.wake.clone();
        self.ocr_loading = true;
        info!("loading OCR models");
        thread::Builder::new()
            .name("overglot-ocr-load".into())
            .spawn(move || {
                ensure_lexicon();
                let result = verify_ocr_models(&manager)
                    .and_then(|()| PpOcrV6Engine::new(&paths, engine_config))
                    .map(|engine| OcrService::start_with_wake(Box::new(engine), wake));
                let _ = commands.send(RuntimeCommand::OcrLoaded(result));
            })
            .expect("spawn OCR loader");
    }

    pub(super) fn on_ocr_loaded(&mut self, result: Result<OcrService, OcrError>) {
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

    pub(super) fn load_translation(&mut self) {
        let config = self.controller.config().clone();
        let translation = &config.translation;
        // The primary engine gates startup: when it cannot be built,
        // translation is disabled with an actionable error while capture and
        // OCR continue. A broken fallback becomes a placeholder that fails
        // its attempts and falls through.
        let primary = translation.primary();
        let mut engines: Vec<Arc<dyn Translator>> = Vec::new();
        let mut warmup_client = None;
        for kind in translation.engines.clone() {
            match build_engine(&config, kind, &mut self.redactions) {
                Ok(built) => {
                    if matches!(kind, EngineKind::OpenAi | EngineKind::GigaChat) {
                        warmup_client = built.client.clone();
                    }
                    engines.push(built.engine);
                }
                Err(reason) if kind == primary => {
                    self.translation_failed = true;
                    self.set_error(reason);
                    return;
                }
                Err(reason) => {
                    warn!(engine = %kind, %reason, "a fallback engine failed to build; it will fail its attempts");
                    engines.push(Arc::new(FailedEngine::new(kind, reason)));
                }
            }
        }
        let deadline = Duration::from_millis(translation.openai.timeout_ms);
        let commands = self.commands.clone();
        let wake = self.wake.clone();
        self.translation_loading = true;
        info!("loading translation engines");
        thread::Builder::new()
            .name("overglot-translation-load".into())
            .spawn(move || {
                let result = (|| {
                    let service = TranslationService::with_wake(
                        engines,
                        warmup_client,
                        deadline,
                        config.translation.max_in_flight,
                        wake,
                    )
                    .map_err(|error| error.to_string())?;
                    service.warmup();
                    Ok(service)
                })();
                let _ = commands.send(RuntimeCommand::TranslationLoaded(Box::new(result)));
            })
            .expect("spawn translation loader");
    }

    pub(super) fn on_translation_loaded(&mut self, result: Result<TranslationService, String>) {
        self.translation_loading = false;
        match result {
            Ok(service) => {
                self.translation = Some(service);
                self.translation_failed = false;
                info!("translation engines ready");
                self.ensure_ready();
            }
            Err(error) => {
                self.translation_failed = true;
                self.set_error(format!("translation client failed to load: {error}"));
            }
        }
    }

    pub(super) fn poll_services(&mut self) {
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
                    engine,
                    fallbacks,
                    failures,
                } => self.handle_pipeline(PipelineEvent::TranslationResult {
                    now_ms: self.now_ms(),
                    tag,
                    result,
                    duration_ms,
                    engine,
                    fallbacks,
                    failures,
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

    pub(super) fn tick(&mut self) {
        if self.pipeline_active && !self.paused.load(Ordering::SeqCst) {
            self.handle_pipeline(PipelineEvent::Tick {
                now_ms: self.now_ms(),
            });
            self.refresh_status_from_pipeline();
        }
    }

    pub(super) fn apply_actions(&mut self, actions: Vec<PipelineAction>) {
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
                PipelineAction::ShowInPlace(content) => self.show_in_place(&content),
                PipelineAction::Hide => self.hide_overlay(),
                PipelineAction::DestroyOverlay => self.destroy_overlay(),
                PipelineAction::History(event) => self.record_history(event),
                PipelineAction::Status(event) => debug!("pipeline status: {event:?}"),
            }
        }
    }

    /// Applies one pipeline history mutation to the bounded buffer.
    pub(super) fn record_history(&mut self, event: HistoryEvent) {
        let changed = match event {
            HistoryEvent::Displayed { seq, entry } => self.history.displayed(seq, entry),
            HistoryEvent::Translated { seq, translation } => {
                self.history.translated(seq, translation)
            }
            HistoryEvent::Failed { seq } => self.history.failed(seq),
        };
        if changed && let Some(reader) = &mut self.history_reader {
            reader.update(self.history.entries(), self.language);
        }
    }

    /// Drops every retained record and closes an open reader.
    pub(super) fn clear_history(&mut self) {
        self.history.clear();
        if let Some(mut reader) = self.history_reader.take() {
            reader.cancel();
        }
    }

    pub(super) fn latest_overlay(&self) -> Option<LatestOverlay> {
        self.latest_panel
            .clone()
            .map(LatestOverlay::Panel)
            .or_else(|| self.latest_in_place.clone().map(LatestOverlay::InPlace))
    }

    pub(super) fn store_latest_overlay(&mut self, content: Option<LatestOverlay>) {
        self.latest_panel = None;
        self.latest_in_place = None;
        match content {
            Some(LatestOverlay::Panel(panel)) => self.latest_panel = Some(panel),
            Some(LatestOverlay::InPlace(content)) => self.latest_in_place = Some(content),
            None => {}
        }
    }

    pub(super) fn restore_overlay_view(&mut self, content: Option<LatestOverlay>) {
        match content {
            Some(LatestOverlay::Panel(panel)) => self.show_overlay(&panel),
            Some(LatestOverlay::InPlace(content)) => self.show_in_place(&content),
            None => {}
        }
    }

    pub(super) fn show_overlay(&mut self, panel: &PanelContent) {
        self.show_view(OverlayView::Panel(panel));
    }

    pub(super) fn show_in_place(&mut self, content: &InPlaceContent) {
        self.show_view(OverlayView::InPlace(content));
    }

    fn show_view(&mut self, view: OverlayView<'_>) {
        let config_mode = self.controller.config().overlay.mode;
        if config_mode != view.mode() {
            debug!(
                expected = config_mode.as_str(),
                actual = view.mode().as_str(),
                "dropping overlay content from the inactive display mode"
            );
            return;
        }
        match &view {
            OverlayView::Panel(panel) => {
                self.latest_panel = Some((*panel).clone());
                self.latest_in_place = None;
                debug!(
                    entries = panel.len(),
                    current = panel.current().map(|entry| entry.text()),
                    "showing overlay panel"
                );
            }
            OverlayView::InPlace(content) => {
                self.latest_in_place = Some((*content).clone());
                self.latest_panel = None;
                debug!(blocks = content.len(), "showing in-place overlay");
            }
        }
        if self.picker.is_some() || self.positioner.is_some() || self.history_reader.is_some() {
            return;
        }
        let overlap = match self.ensure_overlay(view.mode()) {
            Ok(overlap) => overlap,
            Err(error) => {
                self.set_error(format!("overlay is unavailable: {error}"));
                return;
            }
        };
        if overlap {
            if self.overlay_capture_excluded {
                if let Some(overlay) = &mut self.overlay
                    && let Err(error) = show_view_on(overlay.as_mut(), &view)
                {
                    self.overlay = None;
                    self.overlay_capture_excluded = false;
                    self.set_error(format!("overlay failed: {error}"));
                }
                return;
            }
            #[cfg(test)]
            if self.capture_exclusion_ready_override {
                if let Some(overlay) = &mut self.overlay
                    && let Err(error) = show_view_on(overlay.as_mut(), &view)
                {
                    self.overlay = None;
                    self.set_error(format!("overlay failed: {error}"));
                }
                return;
            }
            let mark = self
                .capture_exclusion
                .as_ref()
                .map(KwinCaptureExclusion::report_count)
                .unwrap_or(0);
            if let Some(overlay) = &mut self.overlay
                && let Err(error) = show_view_on(overlay.as_mut(), &view)
            {
                self.overlay = None;
                self.pending_capture_gate = None;
                self.set_error(format!("overlay failed: {error}"));
                return;
            }
            if self.capture_exclusion.is_none() {
                self.overlay = None;
                self.set_error(
                    "overlapping overlay placement requires KWin capture exclusion: \
                     the exclusion bridge is not ready",
                );
                return;
            }
            if self.pending_capture_gate.is_none() {
                self.pending_capture_gate =
                    Some((mark, Instant::now() + std::time::Duration::from_secs(2)));
                debug!(mark, "waiting for KWin overlay capture exclusion");
            }
            return;
        }
        if let Some(overlay) = &mut self.overlay
            && let Err(error) = show_view_on(overlay.as_mut(), &view)
        {
            self.overlay = None;
            self.set_error(format!("overlay failed: {error}"));
        }
    }

    pub(super) fn poll_capture_gate(&mut self) {
        let Some((mark, deadline)) = self.pending_capture_gate else {
            return;
        };
        if self.overlay.is_none() {
            self.pending_capture_gate = None;
            return;
        }
        let Some(bridge) = self.capture_exclusion.as_mut() else {
            self.fail_capture_gate("the exclusion bridge is not ready");
            return;
        };
        match bridge.try_exclusion_since(mark) {
            Ok(Some(_report)) => {
                if let Some(overlay) = &mut self.overlay
                    && let Err(error) = overlay.confirm_capture_exclusion()
                {
                    self.overlay = None;
                    self.pending_capture_gate = None;
                    self.set_error(format!("overlay failed: {error}"));
                    return;
                }
                self.pending_capture_gate = None;
                self.overlay_capture_excluded = true;
                debug!("KWin confirmed capture exclusion; overlay first draw released");
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    self.fail_capture_gate("KWin did not confirm overlay capture exclusion");
                }
            }
            Err(error) => self.fail_capture_gate(&error.to_string()),
        }
    }

    fn fail_capture_gate(&mut self, message: &str) {
        self.pending_capture_gate = None;
        self.overlay_overlap = false;
        self.overlay_capture_excluded = false;
        if let Some(mut overlay) = self.overlay.take() {
            overlay.destroy();
        }
        self.capture_exclusion = None;
        self.set_error(format!(
            "overlapping overlay placement requires KWin capture exclusion: {message}"
        ));
    }

    fn ensure_overlay(&mut self, mode: OverlayMode) -> Result<bool, String> {
        if self.overlay.is_some() {
            if self.overlay_mode == mode {
                return Ok(self.overlay_overlap);
            }
            self.destroy_overlay_surface();
        }
        let (output, region) = {
            let mapping = self
                .mapping
                .as_ref()
                .ok_or_else(|| "capture is not calibrated".to_owned())?;
            let region = mapping
                .logical_rect(self.controller.config().region.clone())
                .map_err(|error| error.to_string())?;
            (mapping.output().clone(), region)
        };
        let config = self.controller.config().clone();
        let position = config.overlay.position;
        let overlap = mode == OverlayMode::InPlace
            || super::capture::overlay_would_overlap(&output, region, &config);
        let position_source = if self.controller.active_profile_overlay_position().is_some() {
            "profile"
        } else {
            "global"
        };
        debug!(
            placement = ?position.placement,
            gap = position.gap_px,
            manual = ?position.manual,
            position_source,
            profile = self.controller.active_profile_name(),
            ?region,
            overlap,
            "overlay placement check"
        );
        if overlap {
            self.ensure_capture_exclusion()?;
        } else {
            self.capture_exclusion = None;
        }
        let request =
            OverlayRequest::new_with_mode(output, region, config.overlay.style, position, mode)
                .map_err(|error| error.to_string())?;
        debug!(
            output = request.output().name(),
            region = ?request.avoid_region(),
            overlap,
            "creating overlay surface"
        );
        let mut overlay = self
            .overlay_backend
            .create(request)
            .map_err(|error| error.to_string())?;
        overlay
            .require_capture_exclusion(overlap)
            .map_err(|error| error.to_string())?;
        self.overlay = Some(overlay);
        self.overlay_overlap = overlap;
        self.overlay_capture_excluded = false;
        self.overlay_mode = mode;
        debug!(mode = mode.as_str(), "overlay surface ready");
        Ok(overlap)
    }

    pub(super) fn hide_overlay(&mut self) {
        self.latest_panel = None;
        self.latest_in_place = None;
        self.pending_capture_gate = None;
        self.hide_overlay_surface();
    }

    pub(super) fn hide_overlay_surface(&mut self) {
        if let Some(overlay) = &mut self.overlay {
            let _ = overlay.hide();
        }
    }

    pub(super) fn destroy_overlay(&mut self) {
        self.latest_panel = None;
        self.latest_in_place = None;
        self.destroy_overlay_surface();
    }

    fn destroy_overlay_surface(&mut self) {
        self.overlay_overlap = false;
        self.overlay_capture_excluded = false;
        self.pending_capture_gate = None;
        if let Some(mut overlay) = self.overlay.take() {
            overlay.destroy();
        }
    }
}

/// One constructed engine plus the pieces the runtime needs outside the
/// trait object: the openai client for connection warmup.
struct BuiltEngine {
    engine: Arc<dyn Translator>,
    client: Option<WarmupClient>,
}

/// Builds one engine of the configured chain. `Err` carries an actionable
/// reason: for the primary it disables translation, for a fallback it becomes
/// a placeholder that fails its attempts.
fn build_engine(
    config: &overglot_settings::Config,
    kind: EngineKind,
    redactions: &mut overglot_core::RedactionRegistry,
) -> Result<BuiltEngine, String> {
    match kind {
        EngineKind::OpenAi => {
            let provider = &config.translation.openai;
            let credential = resolve_credential(provider.api_key.as_ref());
            if provider.api_key_required && credential.is_none() {
                return Err("translation credential is missing".into());
            }
            if let Some(credential) = &credential {
                redactions.add_secret(credential.secret());
            }
            let extra_body = match provider.extra_body.as_deref() {
                Some(text) => match serde_json::from_str::<serde_json::Value>(text) {
                    Ok(value) => Some(value),
                    Err(error) => {
                        return Err(format!("invalid extra translation body: {error}"));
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
            let client =
                OpenAiClient::new(client_config, api_key).map_err(|error| error.to_string())?;
            let engine = Arc::new(OpenAiTranslator::new(
                client.clone(),
                PromptBuilder::new(
                    provider.context_lines,
                    provider.min_context_chars,
                    config.general.translation_style,
                ),
            ));
            Ok(BuiltEngine {
                engine,
                client: Some(WarmupClient::OpenAi(client)),
            })
        }
        EngineKind::GigaChat => {
            let provider = &config.translation.gigachat;
            let credential = resolve_gigachat_credential(provider.auth_key.as_ref());
            let Some(credential) = credential else {
                return Err(
                    "the GigaChat engine needs an authorization key; set it in the translation settings"
                        .into(),
                );
            };
            redactions.add_secret(credential.secret());
            let client = GigaChatClient::new(
                GigaChatClientConfig {
                    model: provider.model.clone(),
                    timeout: Duration::from_millis(config.translation.openai.timeout_ms),
                    ..GigaChatClientConfig::default()
                },
                credential.secret().clone(),
            )
            .map_err(|error| error.to_string())?;
            let engine = Arc::new(GigaChatTranslator::new(
                client.clone(),
                PromptBuilder::new(
                    config.translation.openai.context_lines,
                    config.translation.openai.min_context_chars,
                    config.general.translation_style,
                ),
            ));
            Ok(BuiltEngine {
                engine,
                client: Some(WarmupClient::GigaChat(client)),
            })
        }
        EngineKind::Ollama => {
            let ollama = &config.translation.ollama;
            let client = OllamaClient::new(OllamaClientConfig {
                host: ollama.host.clone(),
                model: ollama.model.clone(),
                timeout: Duration::from_millis(config.translation.openai.timeout_ms),
                stream: ollama.stream,
            })
            .map_err(|error| error.to_string())?;
            let engine = Arc::new(OllamaTranslator::new(
                client,
                PromptBuilder::new(
                    config.translation.openai.context_lines,
                    config.translation.openai.min_context_chars,
                    config.general.translation_style,
                ),
            ));
            Ok(BuiltEngine {
                engine,
                client: None,
            })
        }
        EngineKind::Deepl => {
            // DeepL keys come from the engine's own settings block; the
            // generic OpenAI environment variables do not apply.
            let key = config
                .translation
                .deepl
                .api_key
                .as_ref()
                .map(|key| key.expose().trim().to_owned())
                .filter(|key| !key.is_empty());
            let Some(key) = key else {
                return Err(
                    "the DeepL engine needs an authentication key; set it in the translation settings"
                        .into(),
                );
            };
            let secret = overglot_core::SecretString::new(key);
            redactions.add_secret(&secret);
            let client = DeeplClient::new(
                Some(secret),
                Duration::from_millis(config.translation.openai.timeout_ms),
            );
            Ok(BuiltEngine {
                engine: Arc::new(DeeplTranslator::new(client)),
                client: None,
            })
        }
        EngineKind::Google => Ok(BuiltEngine {
            engine: Arc::new(GoogleTranslator::new(GoogleClient::new(
                Duration::from_millis(config.translation.openai.timeout_ms),
            ))),
            client: None,
        }),
        EngineKind::Bergamot => {
            let root = default_bergamot_root();
            let models = BergamotModels::with_default_registry(root.clone());
            let sidecar = BergamotSidecar::new_with_read_timeout(
                SidecarConfig {
                    binary: None,
                    data_root: root.clone(),
                    config_root: root.join("config"),
                    extra_args: Vec::new(),
                },
                Duration::from_millis(config.translation.openai.timeout_ms),
            );
            Ok(BuiltEngine {
                engine: Arc::new(BergamotTranslator::new(models, sidecar)),
                client: None,
            })
        }
    }
}

/// Installs and loads the English lexicon before the OCR engine starts.
/// Any failure keeps OCR fully functional: the gibberish filter fails open
/// until a later start retries the installation.
fn ensure_lexicon() {
    let manifest = match LexiconManifest::bundled() {
        Ok(manifest) => manifest,
        Err(error) => {
            warn!(%error, "the English lexicon manifest is invalid; the gibberish filter fails open");
            return;
        }
    };
    let installer = LexiconInstaller::new(default_lexicon_root(), manifest);
    ensure_lexicon_with(&installer);
}

fn ensure_lexicon_with(installer: &LexiconInstaller) {
    let ready = if installer.verify() {
        true
    } else {
        match installer.install(true) {
            Ok(true) => {
                info!("installed the English dictionary");
                true
            }
            Ok(false) => {
                warn!(
                    "English dictionary installation is disabled; the gibberish filter fails open"
                );
                false
            }
            Err(error) => {
                warn!(
                    %error,
                    "the English dictionary is unavailable; the gibberish filter fails open \
                     until a later start installs it"
                );
                false
            }
        }
    };
    if ready && !lexicon::init_installed(&installer.aff_path(), &installer.dic_path()) {
        warn!(
            "the installed English dictionary could not be loaded; the gibberish filter fails open"
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::pipeline::state::{
        HistoryEvent, Pipeline, PipelineAction, PipelineConfig, PipelineEvent, PipelineState,
    };
    use overglot_core::{
        EngineKind, HistoryEntry, InPlaceBlock, InPlaceContent, Language, OcrOutcome, OverlayError,
        OverlayEvent, OverlayMode, PanelContent, PanelEntry, PixelRect,
    };
    use overglot_i18n::Language as UiLanguage;
    use overglot_ocr::lexicon_install::{LexiconInstaller, LexiconManifest};
    use std::time::Duration;

    use super::{build_engine, ensure_lexicon_with, verify_ocr_models};
    use crate::runtime::test_support::{
        fake_history_reader, frame, test_mapping, test_runtime, test_runtime_with_in_place_overlay,
        test_runtime_with_overlay,
    };

    #[test]
    fn gigachat_builds_with_its_own_credential_and_reports_the_kind() {
        let mut config = overglot_settings::Config::default();
        config.translation.gigachat.auth_key = Some(overglot_core::SecretString::new("test-key"));
        config.translation.gigachat.model = "GigaChat-3-Lightning".to_owned();
        let mut redactions = overglot_core::RedactionRegistry::default();
        let built = build_engine(&config, EngineKind::GigaChat, &mut redactions)
            .expect("the GigaChat engine builds");
        assert_eq!(built.engine.kind(), EngineKind::GigaChat);

        config.translation.gigachat.auth_key = None;
        let error = match build_engine(&config, EngineKind::GigaChat, &mut redactions) {
            Ok(_) => panic!("a missing GigaChat key must not build"),
            Err(error) => error,
        };
        assert!(error.contains("authorization key"), "{error}");
    }

    #[test]
    fn a_same_size_model_change_fails_load_verification() {
        use overglot_core::OcrError;
        use overglot_ocr::models::{ModelFile, ModelManager, ModelManifest};

        let dir = tempfile::tempdir().unwrap();
        let manager = ModelManager::new(
            dir.path(),
            ModelManifest {
                version: 1,
                engine: "test-engine".into(),
                files: vec![ModelFile {
                    dest: "model.onnx".into(),
                    url: "https://example.test/model.onnx".into(),
                    sha256: "2f05d4b689d270cafb02285f35f44866f7dc8a2d368a3f9d1124373eeab31fb1"
                        .into(),
                    size: 3,
                }],
            },
        );
        std::fs::create_dir_all(manager.root()).unwrap();
        let path = manager.root().join("model.onnx");
        std::fs::write(&path, b"bad").unwrap();
        verify_ocr_models(&manager).expect("the original model verifies");

        std::fs::write(&path, b"bag").unwrap();
        let error = verify_ocr_models(&manager).expect_err("a same-size change is corrupt");
        assert!(matches!(error, OcrError::ModelUnavailable(_)));
        assert!(error.to_string().contains("checksum mismatch"), "{error}");
    }

    #[test]
    fn history_actions_fill_the_buffer_and_update_an_open_reader() {
        let (mut runtime, _shown, _hides) = test_runtime();
        let (reader, updates, _cancels, _results) = fake_history_reader();
        runtime.history_reader = Some(reader);

        runtime.apply_actions(vec![PipelineAction::History(HistoryEvent::Displayed {
            seq: 1,
            entry: HistoryEntry::pending("one"),
        })]);
        assert_eq!(runtime.history.get(1).expect("record").source(), "one");
        assert_eq!(
            updates.lock().unwrap().as_slice(),
            [(1, UiLanguage::Russian)]
        );

        runtime.apply_actions(vec![PipelineAction::History(HistoryEvent::Translated {
            seq: 1,
            translation: "один".into(),
        })]);
        assert_eq!(
            runtime.history.get(1).expect("record").translation(),
            Some("один")
        );
        assert_eq!(
            updates.lock().unwrap().as_slice(),
            [(1, UiLanguage::Russian), (1, UiLanguage::Russian)]
        );

        runtime.apply_actions(vec![PipelineAction::History(HistoryEvent::Failed {
            seq: 99,
        })]);
        assert_eq!(runtime.history.len(), 1);
        assert_eq!(updates.lock().unwrap().len(), 2);
    }

    #[test]
    fn an_unreachable_lexicon_fails_open_without_blocking() {
        let dir = tempfile::tempdir().unwrap();
        // The pinned URL is real, so point the installer at a port that
        // cannot connect to exercise the unreachable path deterministically.
        let mut manifest = LexiconManifest::bundled().unwrap();
        manifest.artifact_url = "http://127.0.0.1:1/hunspell-en_US.zip".to_owned();
        let installer = LexiconInstaller::new(dir.path(), manifest);
        ensure_lexicon_with(&installer);
        assert!(
            !(installer.aff_path().exists() || installer.dic_path().exists()),
            "a failed install leaves nothing behind"
        );
    }

    #[test]
    fn a_verified_dictionary_is_loaded_into_the_filter() {
        let archive = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../overglot-ocr/data/hunspell-en_US.zip");
        if !archive.exists() {
            eprintln!("skipping: the dictionary archive has not been downloaded");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let manifest = LexiconManifest::bundled().unwrap();
        let installer = LexiconInstaller::new(dir.path(), manifest);
        std::fs::create_dir_all(installer.root()).unwrap();
        std::fs::copy(&archive, installer.archive_path()).unwrap();
        assert!(
            installer.install(false).unwrap(),
            "the downloaded archive matches the manifest and unpacks"
        );
        ensure_lexicon_with(&installer);
        assert!(
            overglot_ocr::lexicon::lexicon_available(),
            "the loaded dictionary activates the gibberish filter"
        );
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
        assert!(matches!(runtime.status, crate::tray::TrayStatus::Error(_)));

        runtime.show_overlay(&panel);
        assert_eq!(*creates.lock().unwrap(), 1);
        assert_eq!(shown.lock().unwrap().len(), 2);
        assert!(runtime.overlay.is_some());
    }

    fn in_place_content() -> InPlaceContent {
        InPlaceContent::new(vec![
            InPlaceBlock::new("Имя", PixelRect::new(10, 10, 80, 30).unwrap()).unwrap(),
        ])
    }

    #[test]
    fn in_place_mode_forces_capture_exclusion_and_shows_blocks() {
        let (mut runtime, _, shown_in_place, requests) = test_runtime_with_in_place_overlay();
        runtime.mapping = Some(test_mapping());
        runtime.capture_exclusion_override = Some(Ok(()));
        runtime.capture_exclusion_ready_override = true;
        runtime
            .controller
            .update(|config| config.overlay.mode = OverlayMode::InPlace)
            .unwrap();
        let content = in_place_content();

        runtime.show_in_place(&content);

        assert!(runtime.overlay.is_some());
        assert!(
            runtime.overlay_overlap,
            "in-place content covers the OCR region"
        );
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].mode(), OverlayMode::InPlace);
        assert_eq!(shown_in_place.lock().unwrap().last(), Some(&content));
    }

    #[test]
    fn in_place_mode_drops_panel_content() {
        let (mut runtime, shown, shown_in_place, requests) = test_runtime_with_in_place_overlay();
        runtime.mapping = Some(test_mapping());
        runtime.overlay_mode = OverlayMode::InPlace;
        runtime
            .controller
            .update(|config| config.overlay.mode = OverlayMode::InPlace)
            .unwrap();
        let panel = PanelContent::new(vec![PanelEntry::current("MAP · BRIEF\nGAME · STATS")]);

        runtime.show_overlay(&panel);

        assert!(shown.lock().unwrap().is_empty());
        assert!(shown_in_place.lock().unwrap().is_empty());
        assert!(requests.lock().unwrap().is_empty());
    }

    #[test]
    fn closing_the_history_reader_restores_in_place_content() {
        let (mut runtime, _, shown_in_place, _) = test_runtime_with_in_place_overlay();
        runtime.mapping = Some(test_mapping());
        runtime.capture_exclusion_override = Some(Ok(()));
        runtime.capture_exclusion_ready_override = true;
        runtime
            .controller
            .update(|config| config.overlay.mode = OverlayMode::InPlace)
            .unwrap();
        let content = in_place_content();
        runtime.show_in_place(&content);

        let (reader, _updates, _cancels, results) = fake_history_reader();
        results.lock().unwrap().push_back(Ok(()));
        runtime.history_reader = Some(reader);
        runtime.hide_overlay_surface();
        runtime.poll_history();

        assert!(runtime.history_reader.is_none());
        assert_eq!(shown_in_place.lock().unwrap().last(), Some(&content));
    }

    #[test]
    fn switching_overlay_modes_recreates_the_surface() {
        let (mut runtime, shown, shown_in_place, requests) = test_runtime_with_in_place_overlay();
        runtime.mapping = Some(test_mapping());
        runtime.capture_exclusion_override = Some(Ok(()));
        runtime.capture_exclusion_ready_override = true;
        let panel = PanelContent::new(vec![PanelEntry::current("Привет")]);

        runtime.show_overlay(&panel);
        runtime
            .controller
            .update(|config| config.overlay.mode = OverlayMode::InPlace)
            .unwrap();
        runtime.show_in_place(&in_place_content());
        runtime
            .controller
            .update(|config| config.overlay.mode = OverlayMode::Panel)
            .unwrap();
        runtime.show_overlay(&panel);

        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].mode(), OverlayMode::InPlace);
        assert_eq!(requests[1].mode(), OverlayMode::Panel);
        assert_eq!(shown_in_place.lock().unwrap().len(), 1);
        assert_eq!(shown.lock().unwrap().last(), Some(&panel));
    }

    #[test]
    fn content_from_the_inactive_overlay_mode_is_dropped() {
        let (mut runtime, shown, shown_in_place, _) = test_runtime_with_in_place_overlay();
        runtime.mapping = Some(test_mapping());
        runtime.capture_exclusion_override = Some(Ok(()));
        runtime.capture_exclusion_ready_override = true;
        let content = in_place_content();

        runtime.show_in_place(&content);

        assert!(shown_in_place.lock().unwrap().is_empty());
        assert!(shown.lock().unwrap().is_empty());
        assert!(!runtime.overlay_overlap);
    }

    #[test]
    fn missing_in_place_capture_exclusion_reports_an_error_without_showing() {
        let (mut runtime, _, shown_in_place, requests) = test_runtime_with_in_place_overlay();
        runtime.mapping = Some(test_mapping());
        runtime.capture_exclusion_override = Some(Err("KWin is unavailable".into()));
        runtime
            .controller
            .update(|config| config.overlay.mode = OverlayMode::InPlace)
            .unwrap();

        runtime.show_in_place(&in_place_content());

        assert!(shown_in_place.lock().unwrap().is_empty());
        assert!(requests.lock().unwrap().is_empty());
        assert!(runtime.overlay.is_none());
        assert!(matches!(runtime.status, crate::tray::TrayStatus::Error(_)));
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
}
