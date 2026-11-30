use std::collections::{HashMap, VecDeque};

use overglot_core::{
    AdvanceMode, ContextLine, EngineKind, Frame, HistoryEntry, Language, OcrError, OcrOutcome,
    PanelContent, PanelEntry, PlaceholderMode, Region, Stage, StatusEvent, TranslationContext,
    TranslationError, TranslationRequest, TranslationStyle,
};
use overglot_translation::cache::{CacheKey, TranslationCache, cache_key, plain_cache_key};
use overglot_translation::hygiene::{decode_html_entities, visible_partial_translation};
use overglot_translation::prompt::PromptBuilder;
use regex::Regex;

use crate::pipeline::gate::FrameGate;
use crate::pipeline::idle::{FrameDecision, IdleController, IdleParams};
use crate::translation_service::EngineFailure;

use super::heuristics::{
    FRAGMENT_MERGE_WINDOW_MS, FragmentMerge, ends_sentence, filter_rendered_lines, identity_key,
    is_growth, is_jitter, is_truncation, line_visible_since, looks_like_dialogue, merge_fragment,
    phrase_identity, remove_custom_filter_matches, strip_leading_context_echo,
};

/// Identifies one translation request: the session epoch plus the line's
/// recognition sequence and revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TranslationTag {
    pub generation: u64,
    pub seq: u64,
    pub revision: u64,
}

/// One entry of the fallback chain as the pipeline sees it: the engine kind
/// plus the cache-key components for that engine's settings identity.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineSlot {
    pub kind: EngineKind,
    /// The engine identity string (D4). Empty for bergamot, whose identity is
    /// built per line from the installed package.
    pub identity: String,
    /// The model component of the cache key; empty for plain-text engines.
    pub model: String,
}

/// How the chain served one line: which engine answered, how many fallbacks
/// were attempted, and why the earlier engines failed.
#[derive(Clone, Debug, Default)]
pub struct EngineOutcome {
    pub engine: Option<EngineKind>,
    pub fallbacks: u32,
    pub failures: Vec<EngineFailure>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PipelineConfig {
    pub settle_ms: u64,
    pub growth_settle_ms: u64,
    pub similarity: f32,
    pub linger_ms: u64,
    pub min_text_chars: usize,
    /// Regular expressions whose matching fragments are removed from
    /// recognized text before line creation and translation.
    pub filter_patterns: Vec<String>,
    pub context_lines: usize,
    pub min_context_chars: usize,
    pub target_language: String,
    pub game_notes: String,
    pub translation_style: TranslationStyle,
    /// The ordered fallback chain. The first slot is the primary engine.
    pub engines: Vec<EngineSlot>,
    /// The package ids the catalog requires per pair (`ja-ru`), in
    /// translation order, used to build the bergamot cache identity per line.
    pub bergamot_packages: Vec<(String, Vec<String>)>,
    pub advance_mode: AdvanceMode,
    pub min_visible_ms: u64,
    pub max_pending_lines: usize,
    pub history_slots: u32,
    pub slot_lines: u32,
    pub placeholder: PlaceholderMode,
    pub max_in_flight: usize,
    pub idle: IdleParams,
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            settle_ms: 500,
            growth_settle_ms: 1000,
            similarity: 0.85,
            linger_ms: 2500,
            min_text_chars: 15,
            filter_patterns: Vec::new(),
            context_lines: 3,
            min_context_chars: 20,
            target_language: "ru".to_owned(),
            game_notes: String::new(),
            translation_style: TranslationStyle::Neutral,
            engines: vec![EngineSlot {
                kind: EngineKind::OpenAi,
                identity: "deepseek".to_owned(),
                model: "deepseek-flash".to_owned(),
            }],
            bergamot_packages: Vec::new(),
            advance_mode: AdvanceMode::Auto,
            min_visible_ms: 1000,
            max_pending_lines: 12,
            history_slots: 2,
            slot_lines: 2,
            placeholder: PlaceholderMode::Source,
            max_in_flight: 3,
            idle: IdleParams::default(),
        }
    }
}

fn compile_custom_filters(patterns: &[String]) -> Vec<Regex> {
    patterns
        .iter()
        .filter_map(|pattern| {
            let pattern = pattern.trim();
            if pattern.is_empty() {
                return None;
            }
            match overglot_settings::filters::compile(pattern) {
                Ok(regex) => Some(regex),
                Err(error) => {
                    tracing::warn!(
                        pattern,
                        %error,
                        "skipping an invalid custom OCR filter expression"
                    );
                    None
                }
            }
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PipelineState {
    Idle,
    Watching,
    Settling,
    Translating,
    Showing,
    Paused,
    Error { stage: Stage, message: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum PipelineAction {
    RunOcr {
        frame: Frame,
        generation: u64,
    },
    Translate {
        request: Box<TranslationRequest>,
        /// One cache key per engine, aligned with the configured chain.
        keys: Box<[CacheKey]>,
        tag: TranslationTag,
    },
    CancelTranslation {
        seq: u64,
        revision: u64,
    },
    CancelAllTranslations,
    ShowPanel(PanelContent),
    Hide,
    DestroyOverlay,
    /// A dialogue line entered the visible history or changed translation
    /// state; the runtime keeps it for the history reader.
    History(HistoryEvent),
    Status(StatusEvent),
}

/// One history mutation emitted by the pipeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryEvent {
    /// The line moved into the visible overlay history.
    Displayed { seq: u64, entry: HistoryEntry },
    /// The line received a finished translation.
    Translated { seq: u64, translation: String },
    /// The line's translation failed.
    Failed { seq: u64 },
}

#[derive(Clone, Debug)]
pub enum PipelineEvent {
    Frame {
        now_ms: u64,
        frame: Frame,
    },
    Tick {
        now_ms: u64,
    },
    OcrResult {
        now_ms: u64,
        generation: u64,
        outcome: Result<OcrOutcome, OcrError>,
        duration_ms: u64,
    },
    TranslationDelta {
        now_ms: u64,
        tag: TranslationTag,
        text: String,
        elapsed_ms: u64,
    },
    TranslationResult {
        now_ms: u64,
        tag: TranslationTag,
        result: Result<String, TranslationError>,
        duration_ms: u64,
        /// The engine that served the line: `Some` on success, `None` when
        /// the whole chain failed.
        engine: Option<EngineKind>,
        /// How many fallback attempts the chain made after the primary.
        fallbacks: u32,
        /// The failure reason of each attempted engine, in chain order.
        failures: Vec<EngineFailure>,
    },
    Pause {
        now_ms: u64,
    },
    Resume {
        now_ms: u64,
    },
    SourceEnded {
        now_ms: u64,
    },
    RegionChanged {
        now_ms: u64,
        region: Region,
    },
    SettingsChanged {
        now_ms: u64,
        config: PipelineConfig,
    },
    OverlayStats {
        render_ms: Option<u64>,
        superseded: u64,
    },
    Shutdown {
        now_ms: u64,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diagnostics {
    pub frames_seen: u64,
    pub frames_skipped_unchanged: u64,
    pub frames_skipped_paused: u64,
    pub ocr_runs: u64,
    pub ocr_errors: u64,
    pub last_ocr_ms: Option<u64>,
    pub translation_requests: u64,
    pub translation_errors: u64,
    /// Lines dropped because the provider returned only previous-line context.
    pub context_echo_dropped: u64,
    /// How many lines each engine served, including cache hits.
    pub served_by: HashMap<EngineKind, u64>,
    /// Fallback attempts made after a primary failure.
    pub fallback_attempts: u64,
    /// Lines served by an engine that was not the primary.
    pub fallback_served: u64,
    /// Failed attempts counted per engine.
    pub engine_failures: HashMap<EngineKind, u64>,
    /// The most recent failure reason per engine.
    pub last_engine_failure: HashMap<EngineKind, String>,
    pub last_translation_ms: Option<u64>,
    pub translation_ttft_ms: Option<u64>,
    pub translation_partial_updates: u64,
    pub translation_stream_failures: u64,
    pub cache_hits: u64,
    pub disk_cache_hits: u64,
    pub fuzzy_cache_hits: u64,
    pub fuzzy_cache_misses: u64,
    pub last_fuzzy_similarity: Option<f32>,
    pub late_results: u64,
    pub no_text: u64,
    pub last_skip_reason: Option<&'static str>,
    pub lines_recognized: u64,
    pub transient_lines_dropped: u64,
    pub duplicate_lines_suppressed: u64,
    /// Finished translations dropped because they repeat the newest visible
    /// translated row.
    pub short_text_ignored: u64,
    /// Fragments removed by custom filter patterns.
    pub filter_fragments_removed: u64,
    /// Recognitions emptied by custom filter patterns.
    pub filtered_text_ignored: u64,
    /// OCR text rejected as HUD, map labels or license plates rather than
    /// spoken dialogue.
    pub non_dialogue_ignored: u64,
    pub truncated_variants_suppressed: u64,
    /// Recognitions refreshed as the same phrase instead of starting a new
    /// translation.
    pub phrase_variants_suppressed: u64,
    /// Recognitions whose normalized text contains more than one physical line.
    pub multiline_blocks: u64,
    /// Cross-frame fragments merged into the current line.
    pub line_fragments_merged: u64,
    /// Continuation-looking fragments that did not fit the current line.
    pub line_fragments_unmatched: u64,
    pub lines_translated: u64,
    pub lines_displayed: u64,
    pub display_queue_depth: usize,
    pub display_wait_ms: u64,
    pub display_drops: u64,
    pub translation_in_flight: usize,
    pub translation_queued: usize,
    pub requests_cancelled: u64,
    pub overlay_renders: u64,
    pub overlay_last_render_ms: Option<u64>,
    pub overlay_superseded_updates: u64,
    pub frames_skipped_idle: u64,
    pub idle_lock_enters: u64,
    pub idle_lock_exits: u64,
    pub idle_time_ms: u64,
    pub idle_lock_active: bool,
    pub cadence_transitions: u64,
    pub fast_bursts: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineState {
    Pending,
    Ready,
    Failed,
}

#[derive(Clone, Debug)]
pub(super) struct Line {
    seq: u64,
    revision: u64,
    generation: u64,
    source: String,
    language: Language,
    confidence: f32,
    state: LineState,
    translation: Option<String>,
    partial: Option<String>,
    error: Option<String>,
    first_seen_ms: u64,
    last_changed_ms: u64,
    settle_deadline: Option<u64>,
    stable: bool,
    confirmed: bool,
    /// Set exactly when this line enters the visible history. A displayed line
    /// owns one slot until eviction and cannot be enqueued again.
    displayed: bool,
    growing: bool,
    sentence_end: bool,
    pub(super) ready_since_ms: Option<u64>,
    pub(super) visible_since_ms: Option<u64>,
}

fn history_entry_for(line: &Line) -> HistoryEntry {
    match line.state {
        LineState::Ready => match &line.translation {
            Some(translation) => HistoryEntry::ready(line.source.clone(), translation.clone()),
            None => HistoryEntry::pending(line.source.clone()),
        },
        LineState::Failed => HistoryEntry::failed(line.source.clone()),
        LineState::Pending => HistoryEntry::pending(line.source.clone()),
    }
}

#[derive(Clone, Debug)]
struct PendingRequest {
    keys: Box<[CacheKey]>,
    /// The source line this request translates.
    source_text: String,
    /// Previous-line source/translation pairs included in this request. The
    /// provider may echo them; they must never be shown as the current line.
    context_pairs: Vec<(String, String)>,
    /// Raw streamed text used to sanitize partials while they arrive.
    raw_partial: String,
}

pub struct Pipeline {
    config: PipelineConfig,
    filters: Vec<Regex>,
    prompt: PromptBuilder,
    gate: FrameGate,
    cache: TranslationCache,
    state: PipelineState,
    started: bool,
    paused: bool,
    generation: u64,
    ocr_generation: u64,
    ocr_in_flight: bool,
    queued_frame: Option<Frame>,
    next_seq: u64,
    lines: VecDeque<Line>,
    visible: VecDeque<u64>,
    display_queue: VecDeque<u64>,
    translation_queue: VecDeque<(u64, u64)>,
    pending_requests: HashMap<(u64, u64), PendingRequest>,
    context: Vec<(u64, ContextLine)>,
    last_shown: Option<PanelContent>,
    last_partial_refresh_ms: u64,
    source_present: bool,
    linger_deadline: Option<u64>,
    linger_expired: bool,
    idle: IdleController,
    diagnostics: Diagnostics,
}

impl Pipeline {
    /// Memory-only pipeline used by tests and callers without persistence.
    pub fn new(config: PipelineConfig) -> Self {
        Self::with_cache(config, TranslationCache::new(256))
    }

    pub fn with_cache(config: PipelineConfig, cache: TranslationCache) -> Self {
        let prompt = PromptBuilder::new(
            config.context_lines,
            config.min_context_chars,
            config.translation_style,
        );
        let filters = compile_custom_filters(&config.filter_patterns);
        let idle = IdleController::new(config.idle.clone());
        Self {
            config,
            filters,
            prompt,
            gate: FrameGate::new(0.002),
            idle,
            cache,
            state: PipelineState::Idle,
            started: false,
            paused: false,
            generation: 0,
            ocr_generation: 0,
            ocr_in_flight: false,
            queued_frame: None,
            next_seq: 0,
            lines: VecDeque::new(),
            visible: VecDeque::new(),
            display_queue: VecDeque::new(),
            translation_queue: VecDeque::new(),
            pending_requests: HashMap::new(),
            context: Vec::new(),
            last_shown: None,
            last_partial_refresh_ms: 0,
            source_present: false,
            linger_deadline: None,
            linger_expired: false,
            diagnostics: Diagnostics::default(),
        }
    }

    pub fn state(&self) -> PipelineState {
        self.state.clone()
    }

    /// Read-only inspection of the translation cache, for tests and status.
    pub fn cache(&self) -> &TranslationCache {
        &self.cache
    }

    /// Mutable access used by tests to seed entries.
    pub fn cache_mut(&mut self) -> &mut TranslationCache {
        &mut self.cache
    }

    pub fn diagnostics(&self) -> &Diagnostics {
        &self.diagnostics
    }

    pub fn config(&self) -> &PipelineConfig {
        &self.config
    }

    /// The interval the capture poll should pace frame forwarding by: the
    /// active fps period, or the stretched ladder interval while the idle
    /// mode adapts the cadence.
    pub fn sampling_interval_ms(&self) -> u64 {
        self.idle.sampling_interval_ms()
    }

    pub fn start(&mut self) -> Vec<PipelineAction> {
        if self.started {
            return Vec::new();
        }
        self.started = true;
        self.state = PipelineState::Watching;
        self.gate.reset();
        Vec::new()
    }

    pub fn handle(&mut self, event: PipelineEvent) -> Vec<PipelineAction> {
        let mut actions = Vec::new();
        match event {
            PipelineEvent::Frame { now_ms, frame } => self.on_frame(now_ms, frame, &mut actions),
            PipelineEvent::Tick { now_ms } => self.on_tick(now_ms, &mut actions),
            PipelineEvent::OcrResult {
                now_ms,
                generation,
                outcome,
                duration_ms,
            } => self.on_ocr_result(now_ms, generation, outcome, duration_ms, &mut actions),
            PipelineEvent::TranslationDelta {
                now_ms,
                tag,
                text,
                elapsed_ms,
            } => self.on_translation_delta(now_ms, tag, text, elapsed_ms, &mut actions),
            PipelineEvent::TranslationResult {
                now_ms,
                tag,
                result,
                duration_ms,
                engine,
                fallbacks,
                failures,
            } => self.on_translation_result(
                now_ms,
                tag,
                result,
                duration_ms,
                EngineOutcome {
                    engine,
                    fallbacks,
                    failures,
                },
                &mut actions,
            ),
            PipelineEvent::Pause { now_ms } => self.pause(now_ms, &mut actions),
            PipelineEvent::Resume { now_ms: _ } => self.resume(&mut actions),
            PipelineEvent::SourceEnded { now_ms: _ } => self.source_ended(&mut actions),
            PipelineEvent::RegionChanged {
                now_ms: _,
                region: _,
            } => self.region_changed(&mut actions),
            PipelineEvent::SettingsChanged { now_ms: _, config } => {
                self.settings_changed(config, &mut actions)
            }
            PipelineEvent::OverlayStats {
                render_ms,
                superseded,
            } => {
                if let Some(render_ms) = render_ms {
                    self.diagnostics.overlay_renders += 1;
                    self.diagnostics.overlay_last_render_ms = Some(render_ms);
                }
                self.diagnostics.overlay_superseded_updates = self
                    .diagnostics
                    .overlay_superseded_updates
                    .saturating_add(superseded);
            }
            PipelineEvent::Shutdown { now_ms: _ } => self.shutdown(&mut actions),
        }
        actions
    }

    fn on_frame(&mut self, now_ms: u64, frame: Frame, actions: &mut Vec<PipelineAction>) {
        self.diagnostics.frames_seen += 1;
        if !self.started || self.state == PipelineState::Idle {
            return;
        }
        if self.paused || self.state == PipelineState::Paused {
            self.diagnostics.frames_skipped_paused += 1;
            self.diagnostics.last_skip_reason = Some("paused");
            return;
        }
        if matches!(self.state, PipelineState::Error { .. }) {
            self.state = PipelineState::Watching;
        }
        let was_locked = self.idle.is_locked();
        let lock_age_before = self.idle.lock_age_ms(now_ms);
        let interval_before = self.idle.sampling_interval_ms();
        let observation = self.gate.observe(&frame);
        let decision = self.idle.observe_frame(now_ms, observation.score);
        if was_locked && !self.idle.is_locked() {
            self.record_idle_exit(lock_age_before);
            // Force the next frame through OCR so the changed content is
            // recognized even though the gate already stored its signature.
            self.gate.reset();
        }
        self.diagnostics.fast_bursts = self.idle.bursts_started();
        if self.idle.sampling_interval_ms() != interval_before {
            self.diagnostics.cadence_transitions += 1;
        }
        if !observation.changed {
            self.diagnostics.frames_skipped_unchanged += 1;
            self.diagnostics.last_skip_reason = Some("unchanged");
            return;
        }
        if decision == FrameDecision::SkipLocked {
            self.diagnostics.frames_skipped_idle += 1;
            self.diagnostics.last_skip_reason = Some("idle-lock");
            self.queued_frame = None;
            return;
        }
        if self.ocr_in_flight {
            self.queued_frame = Some(frame);
            self.diagnostics.last_skip_reason = Some("ocr-busy");
            return;
        }
        self.dispatch_ocr(now_ms, frame, actions);
    }

    fn dispatch_ocr(&mut self, _now_ms: u64, frame: Frame, actions: &mut Vec<PipelineAction>) {
        self.ocr_generation += 1;
        self.ocr_in_flight = true;
        self.diagnostics.ocr_runs += 1;
        actions.push(PipelineAction::RunOcr {
            frame,
            generation: self.ocr_generation,
        });
    }

    fn record_idle_exit(&mut self, lock_age: Option<u64>) {
        self.diagnostics.idle_lock_exits += 1;
        self.diagnostics.idle_time_ms = self
            .diagnostics
            .idle_time_ms
            .saturating_add(lock_age.unwrap_or(0));
        self.diagnostics.idle_lock_active = false;
    }

    fn on_ocr_result(
        &mut self,
        now_ms: u64,
        generation: u64,
        outcome: Result<OcrOutcome, OcrError>,
        duration_ms: u64,
        actions: &mut Vec<PipelineAction>,
    ) {
        if generation != self.ocr_generation {
            self.diagnostics.late_results += 1;
            return;
        }
        self.ocr_in_flight = false;
        self.diagnostics.last_ocr_ms = Some(duration_ms);

        match outcome {
            Err(error) => {
                self.diagnostics.ocr_errors += 1;
                self.state = PipelineState::Error {
                    stage: Stage::Ocr,
                    message: error.to_string(),
                };
                actions.push(PipelineAction::Status(StatusEvent::Error {
                    stage: Stage::Ocr,
                    message: error.to_string(),
                }));
            }
            Ok(OcrOutcome::NoText) => {
                self.diagnostics.no_text += 1;
                self.handle_no_text(now_ms, actions);
                actions.push(PipelineAction::Status(StatusEvent::NoText));
            }
            Ok(OcrOutcome::Text {
                text,
                confidence,
                language,
            }) => {
                tracing::debug!(
                    chars = text.chars().count(),
                    confidence,
                    ?language,
                    text = %text,
                    "OCR text"
                );
                self.handle_text(now_ms, text, confidence, language, actions);
                actions.push(PipelineAction::Status(StatusEvent::Ocr {
                    language,
                    confidence,
                    chars: self
                        .lines
                        .back()
                        .map_or(0, |line| line.source.chars().count()),
                    duration_ms,
                }));
            }
        }

        // While the idle lock holds, no further OCR is dispatched; a queued
        // frame is dropped and the next frame after the release is forced
        // through the gate.
        if !self.idle.is_locked()
            && let Some(frame) = self.queued_frame.take()
        {
            self.dispatch_ocr(now_ms, frame, actions);
        }
    }

    fn handle_text(
        &mut self,
        now_ms: u64,
        text: String,
        confidence: f32,
        language: Language,
        actions: &mut Vec<PipelineAction>,
    ) {
        let text = text.trim().to_owned();
        if text.is_empty() {
            self.handle_no_text(now_ms, actions);
            return;
        }
        let (text, removed) = remove_custom_filter_matches(&text, &self.filters);
        if removed > 0 {
            self.diagnostics.filter_fragments_removed = self
                .diagnostics
                .filter_fragments_removed
                .saturating_add(removed as u64);
        }
        if text.is_empty() {
            self.diagnostics.filtered_text_ignored += 1;
            self.diagnostics.last_skip_reason = Some("filtered");
            self.handle_no_text(now_ms, actions);
            return;
        }
        if text.chars().count() < self.config.min_text_chars {
            self.diagnostics.short_text_ignored += 1;
            self.diagnostics.last_skip_reason = Some("short");
            self.handle_no_text(now_ms, actions);
            return;
        }
        if !looks_like_dialogue(&text) {
            self.diagnostics.non_dialogue_ignored += 1;
            self.diagnostics.last_skip_reason = Some("not-dialogue");
            self.handle_no_text(now_ms, actions);
            return;
        }
        if text.contains('\n') {
            self.diagnostics.multiline_blocks += 1;
        }
        let entered_idle = self.idle.note_ocr_text(now_ms, Some(&text));
        if entered_idle {
            self.diagnostics.idle_lock_enters += 1;
            self.diagnostics.idle_lock_active = true;
        }
        self.source_present = true;
        self.linger_deadline = None;
        self.linger_expired = false;

        if let Some(newest) = self.lines.back() {
            if newest.source == text {
                let seq = newest.seq;
                if let Some(line) = self.line_mut(seq) {
                    line.last_changed_ms = now_ms;
                }
                self.update_state();
                self.refresh_panel(actions);
                return;
            }

            if let Some(source) = phrase_identity(&newest.source, &text) {
                let seq = newest.seq;
                if let Some(line) = self.line_mut(seq) {
                    line.last_changed_ms = now_ms;
                    if line.source != source {
                        line.source = source;
                        line.sentence_end = ends_sentence(&line.source);
                    }
                }
                self.diagnostics.phrase_variants_suppressed += 1;
                self.diagnostics.last_skip_reason = Some("phrase");
                self.update_state();
                self.refresh_panel(actions);
                return;
            }

            let growth = is_growth(&newest.source, &text);
            if growth {
                self.apply_growth(now_ms, text, confidence, language, actions);
                return;
            }

            if is_jitter(&newest.source, &text, self.config.similarity) {
                let seq = newest.seq;
                let sentence_end = ends_sentence(&text);
                let was_sentence_end = newest.sentence_end;
                if sentence_end && !was_sentence_end {
                    // A completed line may contain OCR noise in its prefix.
                    // Keep the candidate text so the completed line is
                    // translated once instead of freezing the partial source.
                    self.apply_growth(now_ms, text, confidence, language, actions);
                } else if let Some(line) = self.line_mut(seq) {
                    line.last_changed_ms = now_ms;
                }
                return;
            }

            if is_truncation(&newest.source, &text) {
                let seq = newest.seq;
                self.diagnostics.truncated_variants_suppressed += 1;
                self.diagnostics.last_skip_reason = Some("truncated");
                if let Some(line) = self.line_mut(seq) {
                    line.last_changed_ms = now_ms;
                }
                self.update_state();
                return;
            }

            if now_ms.saturating_sub(newest.first_seen_ms) <= FRAGMENT_MERGE_WINDOW_MS {
                let merge = merge_fragment(&newest.source, &text);
                let seq = newest.seq;
                match merge {
                    FragmentMerge::Merged(merged) => {
                        self.diagnostics.line_fragments_merged += 1;
                        self.apply_growth(now_ms, merged, confidence, language, actions);
                        return;
                    }
                    FragmentMerge::Contained => {
                        if let Some(line) = self.line_mut(seq) {
                            line.last_changed_ms = now_ms;
                        }
                        self.update_state();
                        self.refresh_panel(actions);
                        return;
                    }
                    FragmentMerge::Unmatched => {
                        self.diagnostics.line_fragments_unmatched += 1;
                    }
                    FragmentMerge::None => {}
                }
            }
        }

        if let Some(seq) = self.recent_duplicate(&text) {
            let dropped = self.discard_provisional_after(seq);
            if dropped > 0 {
                self.diagnostics.transient_lines_dropped += dropped as u64;
                self.diagnostics.duplicate_lines_suppressed += 1;
                self.diagnostics.last_skip_reason = Some("duplicate");
                if let Some(line) = self.line_mut(seq) {
                    line.last_changed_ms = now_ms;
                }
                self.update_state();
                self.refresh_panel(actions);
                return;
            }
        }

        self.start_new_line(now_ms, text, confidence, language);
        self.update_state();
        self.refresh_panel(actions);
    }

    fn apply_growth(
        &mut self,
        now_ms: u64,
        text: String,
        confidence: f32,
        language: Language,
        actions: &mut Vec<PipelineAction>,
    ) {
        let Some(seq) = self.lines.back().map(|line| line.seq) else {
            return;
        };
        let generation = self.generation;
        let settle_ms = self.config.settle_ms;
        let growth_settle_ms = self.config.growth_settle_ms;
        let old_revision = {
            let Some(line) = self.line_mut(seq) else {
                return;
            };
            let old_revision = line.revision;
            line.revision = line.revision.saturating_add(1);
            line.generation = generation;
            line.source = text;
            line.confidence = confidence;
            line.language = language;
            line.last_changed_ms = now_ms;
            line.growing = true;
            line.sentence_end = ends_sentence(&line.source);
            line.state = LineState::Pending;
            line.translation = None;
            line.partial = None;
            line.error = None;
            line.ready_since_ms = None;
            line.stable = false;
            let delay = if line.growing && !line.sentence_end {
                growth_settle_ms
            } else {
                settle_ms
            };
            line.settle_deadline = Some(now_ms.saturating_add(delay));
            old_revision
        };
        self.cancel_request(seq, old_revision, now_ms, actions);
        self.translation_queue
            .retain(|&(queued_seq, revision)| !(queued_seq == seq && revision == old_revision));
        self.display_queue.retain(|queued| *queued != seq);
        self.context.retain(|(line_seq, _)| *line_seq != seq);
        self.update_state();
        self.refresh_panel(actions);
    }

    fn start_new_line(&mut self, now_ms: u64, text: String, confidence: f32, language: Language) {
        let dropped = self.discard_provisional_tail();
        if dropped > 0 {
            self.diagnostics.transient_lines_dropped += dropped as u64;
            self.diagnostics.last_skip_reason = Some("provisional");
        }
        self.next_seq += 1;
        let seq = self.next_seq;
        let sentence_end = ends_sentence(&text);
        let delay = self.config.settle_ms;
        self.lines.push_back(Line {
            seq,
            revision: 1,
            generation: self.generation,
            source: text,
            language,
            confidence,
            state: LineState::Pending,
            translation: None,
            partial: None,
            error: None,
            first_seen_ms: now_ms,
            last_changed_ms: now_ms,
            settle_deadline: Some(now_ms.saturating_add(delay)),
            stable: false,
            confirmed: false,
            displayed: false,
            growing: false,
            sentence_end,
            ready_since_ms: None,
            visible_since_ms: None,
        });
        self.state = PipelineState::Settling;
        self.linger_deadline = None;
        self.linger_expired = false;
    }

    fn handle_no_text(&mut self, now_ms: u64, actions: &mut Vec<PipelineAction>) {
        self.idle.note_ocr_text(now_ms, None);
        // A line that never survived its settle window is an OCR false
        // positive, not part of the dialogue history.
        let dropped = self.discard_provisional_tail();
        if dropped > 0 {
            self.diagnostics.transient_lines_dropped += dropped as u64;
            self.diagnostics.last_skip_reason = Some("provisional");
        }
        // Repeated NoText results (the game keeps animating behind an empty
        // subtitle area) must not restart the linger timer forever. Arm it
        // once per absence, then let the tick hide the panel.
        let first_absence = self.linger_deadline.is_none() && !self.linger_expired;
        self.source_present = false;
        self.update_state();
        if self.lines.is_empty() {
            self.linger_deadline = None;
            self.refresh_panel(actions);
            return;
        }
        if self.config.linger_ms == 0 {
            if self.has_pending_lines() {
                self.linger_expired = true;
            } else {
                self.clear_dialogue(actions);
                self.update_state();
            }
            return;
        }
        if first_absence {
            self.linger_deadline = Some(now_ms.saturating_add(self.config.linger_ms));
        }
        self.refresh_panel(actions);
    }

    fn on_tick(&mut self, now_ms: u64, actions: &mut Vec<PipelineAction>) {
        if !self.started || self.paused || self.state == PipelineState::Idle {
            return;
        }
        if matches!(self.state, PipelineState::Error { .. }) {
            self.update_state();
        }

        let was_locked = self.idle.is_locked();
        let lock_age_before = self.idle.lock_age_ms(now_ms);
        let interval_before = self.idle.sampling_interval_ms();
        self.idle.tick(now_ms);
        if was_locked && !self.idle.is_locked() {
            self.record_idle_exit(lock_age_before);
            self.gate.reset();
        }
        if self.idle.sampling_interval_ms() != interval_before {
            self.diagnostics.cadence_transitions += 1;
        }

        let due: Vec<u64> = self
            .lines
            .iter()
            .filter(|line| {
                line.settle_deadline
                    .is_some_and(|deadline| now_ms >= deadline)
            })
            .map(|line| line.seq)
            .collect();
        for seq in due {
            let mut confirmed_now = false;
            if let Some(line) = self.line_mut(seq) {
                line.settle_deadline = None;
                line.stable = true;
                if !line.confirmed {
                    line.confirmed = true;
                    confirmed_now = true;
                }
            }
            if confirmed_now {
                self.diagnostics.lines_recognized += 1;
            }
            self.enqueue_display(seq, now_ms, actions);
            self.request_translation(seq, now_ms, actions);
        }

        self.pump_display(now_ms, actions);
        self.pump_translations(now_ms, actions);

        if let Some(deadline) = self.linger_deadline
            && now_ms >= deadline
        {
            self.linger_deadline = None;
            if self.has_pending_lines() {
                self.linger_expired = true;
            } else {
                self.clear_dialogue(actions);
            }
        }

        self.update_state();
        self.refresh_panel(actions);
    }

    fn enqueue_display(&mut self, seq: u64, now_ms: u64, actions: &mut Vec<PipelineAction>) {
        self.pump_display(now_ms, actions);
        if self.visible.contains(&seq) || self.display_queue.contains(&seq) {
            return;
        }
        if !self
            .line(seq)
            .is_some_and(|line| !line.displayed && line.stable && line.state == LineState::Pending)
        {
            return;
        }
        if self.display_queue.len() >= self.config.max_pending_lines
            && let Some(dropped) = self.display_queue.pop_front()
        {
            let revision = self.line(dropped).map(|line| line.revision).unwrap_or(0);
            self.cancel_request(dropped, revision, 0, actions);
            self.remove_line(dropped);
            self.diagnostics.display_drops += 1;
            actions.push(PipelineAction::Status(StatusEvent::Error {
                stage: Stage::Pipeline,
                message: format!(
                    "display queue overflow: dropped the oldest unseen line ({dropped})"
                ),
            }));
        }
        self.display_queue.push_back(seq);
        self.diagnostics.display_queue_depth = self.display_queue.len();
    }

    fn pump_display(&mut self, now_ms: u64, actions: &mut Vec<PipelineAction>) {
        let capacity = self.config.history_slots as usize + 1;
        let mut changed = false;
        loop {
            if self.display_queue.is_empty() {
                break;
            }
            if self.visible.len() < capacity {
                if self.current_holds_display(now_ms) {
                    break;
                }
                let Some(seq) = self.display_queue.pop_front() else {
                    break;
                };
                let Some(line) = self.line(seq) else {
                    continue;
                };
                if line.displayed {
                    continue;
                }
                let wait = now_ms.saturating_sub(line.first_seen_ms);
                if let Some(line) = self.line_mut(seq) {
                    line.visible_since_ms = Some(now_ms);
                    line.displayed = true;
                }
                self.visible.push_back(seq);
                self.diagnostics.display_wait_ms = wait;
                self.diagnostics.lines_displayed += 1;
                if let Some(entry) = self.line(seq).map(history_entry_for) {
                    actions.push(PipelineAction::History(HistoryEvent::Displayed {
                        seq,
                        entry,
                    }));
                }
                changed = true;
                continue;
            }
            let Some(&oldest) = self.visible.front() else {
                break;
            };
            let can_evict = self.line(oldest).is_some_and(|line| {
                let ready = line.state != LineState::Pending;
                let timed = self.config.advance_mode == AdvanceMode::Manual
                    || line_visible_since(line).is_some_and(|since| {
                        now_ms.saturating_sub(since) >= self.config.min_visible_ms
                    });
                ready && timed
            });
            if !can_evict {
                break;
            }
            self.visible.pop_front();
            self.remove_line(oldest);
            changed = true;
        }
        self.diagnostics.display_queue_depth = self.display_queue.len();
        if changed {
            self.refresh_panel(actions);
        }
    }

    /// In auto mode the current slot is held until its line has a translation
    /// (or has failed) and the translation has been visible for the configured
    /// minimum. Queued lines wait instead of demoting it while it is still
    /// pending or too fresh.
    fn current_holds_display(&self, now_ms: u64) -> bool {
        if self.config.advance_mode == AdvanceMode::Manual || self.config.min_visible_ms == 0 {
            return false;
        }
        let Some(&current) = self.visible.back() else {
            return false;
        };
        self.line(current).is_some_and(|line| {
            if line.state == LineState::Pending {
                return true;
            }
            line_visible_since(line)
                .is_some_and(|since| now_ms.saturating_sub(since) < self.config.min_visible_ms)
        })
    }

    fn request_translation(&mut self, seq: u64, now_ms: u64, actions: &mut Vec<PipelineAction>) {
        let Some((revision, language)) = self
            .line(seq)
            .filter(|line| line.stable && line.state == LineState::Pending)
            .map(|line| (line.revision, line.language))
        else {
            return;
        };
        if self.translation_queue.contains(&(seq, revision)) {
            return;
        }
        let Some(source_text) = self.line(seq).map(|line| line.source.clone()) else {
            return;
        };
        let context = match self.context_for(seq) {
            Ok(context) => context,
            Err(error) => {
                self.mark_line_failed(seq, revision, &error, now_ms, actions);
                return;
            }
        };
        let request = match TranslationRequest::new(source_text.clone(), context, self.generation) {
            Ok(request) => request,
            Err(error) => {
                self.mark_line_failed(seq, revision, &error, now_ms, actions);
                return;
            }
        };
        let keys = self.build_keys(&request, language);
        let disk_hits_before = self.cache.disk_hits();
        let fuzzy_hits_before = self.cache.fuzzy_hits();
        if let Some(cached) = self
            .cache
            .lookup_chain(&keys)
            .map(|(_, text)| text.to_owned())
        {
            if self.cache.disk_hits() > disk_hits_before {
                self.diagnostics.disk_cache_hits += 1;
            }
            self.diagnostics.cache_hits += 1;
            self.record_fuzzy_hit(fuzzy_hits_before);
            self.fill_line(
                seq,
                revision,
                decode_html_entities(&cached),
                now_ms,
                actions,
            );
            return;
        }
        self.translation_queue.push_back((seq, revision));
        self.pump_translations(now_ms, actions);
    }

    /// Builds one cache key per engine of the chain, aligned with the
    /// configured order: instruction-capable engines hash the prompt, plain
    /// text engines key on the text and pair only.
    fn build_keys(&self, request: &TranslationRequest, language: Language) -> Box<[CacheKey]> {
        self.config
            .engines
            .iter()
            .map(|slot| self.engine_key(slot, request, language))
            .collect()
    }

    fn engine_key(
        &self,
        slot: &EngineSlot,
        request: &TranslationRequest,
        language: Language,
    ) -> CacheKey {
        match slot.kind {
            EngineKind::OpenAi | EngineKind::Ollama => cache_key(
                request,
                language,
                slot.kind,
                &slot.identity,
                &slot.model,
                &self.prompt,
            ),
            EngineKind::Bergamot => {
                let target = request.context().target_language();
                let pair = format!("{}-{}", language.as_str(), target);
                let packages = self
                    .config
                    .bergamot_packages
                    .iter()
                    .find(|(key, _)| *key == pair)
                    .map(|(_, ids)| ids.as_slice());
                let identity = match packages {
                    Some(ids) if !ids.is_empty() => format!(
                        "bergamot:{}-{}:{}",
                        language.as_str(),
                        target,
                        ids.join("+")
                    ),
                    _ => format!("bergamot:{}-{}:missing", language.as_str(), target),
                };
                plain_cache_key(request, language, slot.kind, &identity)
            }
            EngineKind::Deepl | EngineKind::Google => {
                plain_cache_key(request, language, slot.kind, &slot.identity)
            }
        }
    }

    /// Copies the fuzzy-hit delta into the diagnostics after a served lookup.
    /// Misses are counted only where a miss dispatches to the provider
    /// (`pump_translations`): a miss here is immediately retried there, so
    /// counting both would double the counter.
    fn record_fuzzy_hit(&mut self, fuzzy_hits_before: u64) {
        if self.cache.fuzzy_hits() > fuzzy_hits_before {
            self.diagnostics.fuzzy_cache_hits += 1;
            self.diagnostics.last_fuzzy_similarity = self.cache.last_fuzzy_similarity();
        }
    }

    fn pump_translations(&mut self, now_ms: u64, actions: &mut Vec<PipelineAction>) {
        while self.pending_requests.len() < self.config.max_in_flight.max(1) {
            let Some((seq, revision)) = self.translation_queue.pop_front() else {
                break;
            };
            let Some((source_text, language)) = self
                .line(seq)
                .filter(|line| {
                    line.revision == revision && line.stable && line.state == LineState::Pending
                })
                .map(|line| (line.source.clone(), line.language))
            else {
                continue;
            };
            let context = match self.context_for(seq) {
                Ok(context) => context,
                Err(error) => {
                    self.mark_line_failed(seq, revision, &error, now_ms, actions);
                    continue;
                }
            };
            let context_pairs = context
                .previous_lines()
                .iter()
                .map(|line| (line.source().to_owned(), line.translation().to_owned()))
                .collect();
            let request =
                match TranslationRequest::new(source_text.clone(), context, self.generation) {
                    Ok(request) => request,
                    Err(error) => {
                        self.mark_line_failed(seq, revision, &error, now_ms, actions);
                        continue;
                    }
                };
            let keys = self.build_keys(&request, language);
            let disk_hits_before = self.cache.disk_hits();
            let fuzzy_hits_before = self.cache.fuzzy_hits();
            let fuzzy_misses_before = self.cache.fuzzy_misses();
            if let Some(cached) = self
                .cache
                .lookup_chain(&keys)
                .map(|(_, text)| text.to_owned())
            {
                if self.cache.disk_hits() > disk_hits_before {
                    self.diagnostics.disk_cache_hits += 1;
                }
                self.diagnostics.cache_hits += 1;
                self.record_fuzzy_hit(fuzzy_hits_before);
                self.fill_line(
                    seq,
                    revision,
                    decode_html_entities(&cached),
                    now_ms,
                    actions,
                );
                continue;
            }
            if self.cache.fuzzy_misses() > fuzzy_misses_before {
                self.diagnostics.fuzzy_cache_misses += 1;
            }
            self.diagnostics.translation_requests += 1;
            self.pending_requests.insert(
                (seq, revision),
                PendingRequest {
                    keys,
                    source_text: source_text.clone(),
                    context_pairs,
                    raw_partial: String::new(),
                },
            );
            let tag = TranslationTag {
                generation: self.generation,
                seq,
                revision,
            };
            self.state = PipelineState::Translating;
            actions.push(PipelineAction::Status(StatusEvent::Translating {
                chars: source_text.chars().count(),
                generation: self.generation,
            }));
            actions.push(PipelineAction::Translate {
                request: Box::new(request),
                keys: self
                    .pending_requests
                    .get(&(seq, revision))
                    .map(|pending| pending.keys.clone())
                    .unwrap_or_default(),
                tag,
            });
        }
        self.diagnostics.translation_in_flight = self.pending_requests.len();
        self.diagnostics.translation_queued = self.translation_queue.len();
    }

    /// The cache key of the serving engine, looked up by kind in the chain.
    /// A kind outside the chain (or a failed chain) leaves nothing to store.
    fn serving_key(&self, keys: &[CacheKey], engine: Option<EngineKind>) -> Option<CacheKey> {
        let engine = engine?;
        self.config
            .engines
            .iter()
            .position(|slot| slot.kind == engine)
            .and_then(|index| keys.get(index))
            .cloned()
    }

    /// Records served-engine and fallback counters for one finished slot.
    fn record_engine_diagnostics(&mut self, outcome: &EngineOutcome) {
        if let Some(engine) = outcome.engine {
            *self.diagnostics.served_by.entry(engine).or_insert(0) += 1;
            if self
                .config
                .engines
                .first()
                .is_some_and(|primary| primary.kind != engine)
            {
                self.diagnostics.fallback_served += 1;
            }
        }
        self.diagnostics.fallback_attempts += u64::from(outcome.fallbacks);
        for failure in &outcome.failures {
            *self
                .diagnostics
                .engine_failures
                .entry(failure.engine)
                .or_insert(0) += 1;
            self.diagnostics
                .last_engine_failure
                .insert(failure.engine, failure.reason.clone());
        }
    }

    fn context_for(&self, seq: u64) -> Result<TranslationContext, TranslationError> {
        let mut previous: Vec<ContextLine> = self
            .context
            .iter()
            .filter(|(line_seq, _)| *line_seq < seq)
            .map(|(_, line)| line.clone())
            .collect();
        if previous.len() > self.config.context_lines {
            let excess = previous.len() - self.config.context_lines;
            previous.drain(..excess);
        }
        TranslationContext::new(
            previous,
            self.config.game_notes.clone(),
            self.config.target_language.clone(),
        )
    }

    fn on_translation_delta(
        &mut self,
        now_ms: u64,
        tag: TranslationTag,
        text: String,
        elapsed_ms: u64,
        actions: &mut Vec<PipelineAction>,
    ) {
        if tag.generation != self.generation {
            return;
        }
        let Some((revision, state)) = self.line(tag.seq).map(|line| (line.revision, line.state))
        else {
            return;
        };
        if revision != tag.revision || state != LineState::Pending {
            return;
        }
        let visible = {
            let Some(pending) = self.pending_requests.get_mut(&(tag.seq, tag.revision)) else {
                return;
            };
            pending.raw_partial.push_str(&text);
            strip_leading_context_echo(
                &pending.raw_partial,
                &pending.source_text,
                &pending.context_pairs,
                true,
            )
        };
        let filtered = if visible.is_empty() {
            None
        } else {
            filter_rendered_lines(&visible)
        };
        if let Some(line) = self.line_mut(tag.seq) {
            line.partial = filtered;
        }
        self.diagnostics.translation_partial_updates += 1;
        if self.diagnostics.translation_ttft_ms.is_none() {
            self.diagnostics.translation_ttft_ms = Some(elapsed_ms);
        }
        if self.diagnostics.translation_partial_updates == 1
            || now_ms.saturating_sub(self.last_partial_refresh_ms) >= 50
        {
            self.last_partial_refresh_ms = now_ms;
            self.refresh_panel(actions);
        }
    }

    fn on_translation_result(
        &mut self,
        now_ms: u64,
        tag: TranslationTag,
        result: Result<String, TranslationError>,
        duration_ms: u64,
        outcome: EngineOutcome,
        actions: &mut Vec<PipelineAction>,
    ) {
        self.record_engine_diagnostics(&outcome);
        let engine = outcome.engine;
        let pending = self.pending_requests.remove(&(tag.seq, tag.revision));
        if pending.is_none() || tag.generation != self.generation {
            self.diagnostics.late_results += 1;
            self.pump_translations(now_ms, actions);
            self.update_state();
            return;
        }
        self.diagnostics.last_translation_ms = Some(duration_ms);

        match result {
            Ok(text) => {
                let text = match pending.as_ref() {
                    Some(pending) => strip_leading_context_echo(
                        &text,
                        &pending.source_text,
                        &pending.context_pairs,
                        false,
                    ),
                    None => text,
                };
                if text.is_empty() {
                    self.diagnostics.context_echo_dropped += 1;
                    let matches = self
                        .line(tag.seq)
                        .is_some_and(|line| line.revision == tag.revision);
                    if matches {
                        self.remove_line(tag.seq);
                        self.update_state();
                        self.refresh_panel(actions);
                    } else {
                        self.diagnostics.late_results += 1;
                    }
                } else {
                    if let Some(pending) = pending
                        && let Some(key) = self.serving_key(&pending.keys, engine)
                    {
                        self.cache.store(key, text.clone());
                    }
                    let matches = self
                        .line(tag.seq)
                        .is_some_and(|line| line.revision == tag.revision);
                    if matches {
                        self.fill_line(tag.seq, tag.revision, text, now_ms, actions);
                    } else {
                        self.diagnostics.late_results += 1;
                        if self.line(tag.seq).is_none() {
                            actions.push(PipelineAction::History(HistoryEvent::Translated {
                                seq: tag.seq,
                                translation: text,
                            }));
                        }
                    }
                }
            }
            Err(error) => {
                self.diagnostics.translation_errors += 1;
                let matches = self
                    .line(tag.seq)
                    .is_some_and(|line| line.revision == tag.revision);
                if matches {
                    if self
                        .line(tag.seq)
                        .is_some_and(|line| line.partial.is_some())
                    {
                        self.diagnostics.translation_stream_failures += 1;
                    }
                    self.mark_line_failed(tag.seq, tag.revision, &error, now_ms, actions);
                } else {
                    self.diagnostics.late_results += 1;
                    if self.line(tag.seq).is_none() {
                        actions.push(PipelineAction::History(HistoryEvent::Failed {
                            seq: tag.seq,
                        }));
                    }
                }
                actions.push(PipelineAction::Status(StatusEvent::Error {
                    stage: Stage::Translation,
                    message: error.to_string(),
                }));
            }
        }

        self.pump_translations(now_ms, actions);
        self.pump_display(now_ms, actions);
        if !self.source_present && self.linger_expired && !self.has_pending_lines() {
            if self.config.linger_ms == 0 {
                self.clear_dialogue(actions);
            } else {
                self.linger_deadline = Some(now_ms.saturating_add(self.config.linger_ms));
                self.linger_expired = false;
            }
        }
        self.update_state();
        self.refresh_panel(actions);
    }

    fn fill_line(
        &mut self,
        seq: u64,
        revision: u64,
        text: String,
        now_ms: u64,
        actions: &mut Vec<PipelineAction>,
    ) {
        let filtered = {
            let Some(line) = self.line(seq) else {
                return;
            };
            if line.revision != revision || line.state == LineState::Ready {
                return;
            }
            filter_rendered_lines(&text)
        };
        let Some(text) = filtered else {
            self.remove_line(seq);
            self.update_state();
            self.refresh_panel(actions);
            return;
        };
        let Some(line) = self.line_mut(seq) else {
            return;
        };
        let source = line.source.clone();
        line.state = LineState::Ready;
        line.translation = Some(text.clone());
        line.partial = None;
        line.error = None;
        line.ready_since_ms = Some(now_ms);
        self.diagnostics.lines_translated += 1;
        actions.push(PipelineAction::History(HistoryEvent::Translated {
            seq,
            translation: text.clone(),
        }));
        if let Ok(context_line) = ContextLine::new(source, text) {
            self.context.retain(|(line_seq, _)| *line_seq != seq);
            let position = self
                .context
                .partition_point(|(line_seq, _)| *line_seq < seq);
            self.context.insert(position, (seq, context_line));
            while self.context.len() > self.config.context_lines {
                self.context.remove(0);
            }
        }
        self.refresh_panel(actions);
    }

    fn mark_line_failed(
        &mut self,
        seq: u64,
        revision: u64,
        error: &TranslationError,
        now_ms: u64,
        actions: &mut Vec<PipelineAction>,
    ) {
        let Some(line) = self.line_mut(seq) else {
            return;
        };
        if line.revision != revision {
            return;
        }
        line.state = LineState::Failed;
        line.error = Some(error.to_string());
        line.translation = None;
        line.ready_since_ms = Some(now_ms);
        actions.push(PipelineAction::History(HistoryEvent::Failed { seq }));
        self.refresh_panel(actions);
    }

    fn cancel_request(
        &mut self,
        seq: u64,
        revision: u64,
        now_ms: u64,
        actions: &mut Vec<PipelineAction>,
    ) {
        self.translation_queue
            .retain(|&(queued_seq, queued_revision)| {
                !(queued_seq == seq && queued_revision == revision)
            });
        if self.pending_requests.remove(&(seq, revision)).is_some() {
            self.diagnostics.requests_cancelled += 1;
            actions.push(PipelineAction::CancelTranslation { seq, revision });
            self.pump_translations(now_ms, actions);
        }
    }

    fn cancel_all(&mut self, actions: &mut Vec<PipelineAction>) {
        let outstanding = self.pending_requests.len() + self.translation_queue.len();
        if outstanding > 0 {
            self.diagnostics.requests_cancelled += outstanding as u64;
            actions.push(PipelineAction::CancelAllTranslations);
        }
        self.pending_requests.clear();
        self.translation_queue.clear();
        self.diagnostics.translation_in_flight = 0;
        self.diagnostics.translation_queued = 0;
    }

    fn clear_dialogue(&mut self, actions: &mut Vec<PipelineAction>) {
        tracing::debug!(
            lines = self.lines.len(),
            visible = self.visible.len(),
            "clearing dialogue"
        );
        self.lines.clear();
        self.visible.clear();
        self.display_queue.clear();
        self.translation_queue.clear();
        self.pending_requests.clear();
        self.diagnostics.translation_in_flight = 0;
        self.diagnostics.translation_queued = 0;
        self.diagnostics.display_queue_depth = 0;
        self.source_present = false;
        self.linger_deadline = None;
        self.linger_expired = false;
        if self.last_shown.take().is_some() {
            actions.push(PipelineAction::Hide);
        }
    }

    fn pause(&mut self, _now_ms: u64, actions: &mut Vec<PipelineAction>) {
        if !self.started || self.paused {
            return;
        }
        self.paused = true;
        self.generation += 1;
        self.ocr_generation += 1;
        self.ocr_in_flight = false;
        self.queued_frame = None;
        self.cancel_all(actions);
        self.clear_dialogue(actions);
        self.idle.reset();
        self.diagnostics.idle_lock_active = false;
        self.state = PipelineState::Paused;
        actions.push(PipelineAction::Hide);
        actions.push(PipelineAction::Status(StatusEvent::Paused));
    }

    fn resume(&mut self, _actions: &mut Vec<PipelineAction>) {
        if !self.paused {
            return;
        }
        self.paused = false;
        self.state = PipelineState::Watching;
        self.gate.reset();
        self.queued_frame = None;
        self.ocr_in_flight = false;
        self.ocr_generation += 1;
        self.generation += 1;
        self.idle.reset();
    }

    fn source_ended(&mut self, actions: &mut Vec<PipelineAction>) {
        self.generation += 1;
        self.ocr_generation += 1;
        self.ocr_in_flight = false;
        self.queued_frame = None;
        self.cancel_all(actions);
        self.clear_dialogue(actions);
        self.context.clear();
        self.idle.reset();
        self.diagnostics.idle_lock_active = false;
        self.state = PipelineState::Error {
            stage: Stage::Capture,
            message: "capture stream ended".into(),
        };
        actions.push(PipelineAction::Hide);
        actions.push(PipelineAction::Status(StatusEvent::Error {
            stage: Stage::Capture,
            message: "capture stream ended".into(),
        }));
    }

    fn region_changed(&mut self, actions: &mut Vec<PipelineAction>) {
        self.generation += 1;
        self.ocr_generation += 1;
        self.ocr_in_flight = false;
        self.queued_frame = None;
        self.cancel_all(actions);
        self.clear_dialogue(actions);
        self.context.clear();
        self.gate.reset();
        self.idle.reset();
        self.diagnostics.idle_lock_active = false;
        self.state = PipelineState::Watching;
        actions.push(PipelineAction::Hide);
    }

    fn settings_changed(&mut self, config: PipelineConfig, actions: &mut Vec<PipelineAction>) {
        // Context changes are separated by the cache key. The entries are kept
        // so switching back to a previous profile can reuse them; the journal
        // has its own LRU bounds. The dialogue session itself still resets.
        self.config = config;
        self.filters = compile_custom_filters(&self.config.filter_patterns);
        self.prompt = PromptBuilder::new(
            self.config.context_lines,
            self.config.min_context_chars,
            self.config.translation_style,
        );
        self.idle = IdleController::new(self.config.idle.clone());
        self.diagnostics.idle_lock_active = false;
        self.region_changed(actions);
    }

    fn shutdown(&mut self, actions: &mut Vec<PipelineAction>) {
        self.cache.flush();
        self.generation += 1;
        self.ocr_generation += 1;
        self.ocr_in_flight = false;
        self.queued_frame = None;
        self.cancel_all(actions);
        self.clear_dialogue(actions);
        self.context.clear();
        self.idle.reset();
        self.diagnostics.idle_lock_active = false;
        self.state = PipelineState::Idle;
        self.started = false;
        self.paused = false;
        actions.push(PipelineAction::Hide);
        actions.push(PipelineAction::DestroyOverlay);
        actions.push(PipelineAction::Status(StatusEvent::Idle));
    }

    fn update_state(&mut self) {
        if !self.started {
            self.state = PipelineState::Idle;
            return;
        }
        if self.paused {
            self.state = PipelineState::Paused;
            return;
        }
        if matches!(self.state, PipelineState::Error { .. }) {
            return;
        }
        if self.lines.iter().any(|line| line.settle_deadline.is_some()) {
            self.state = PipelineState::Settling;
        } else if !self.pending_requests.is_empty() || !self.translation_queue.is_empty() {
            self.state = PipelineState::Translating;
        } else if !self.visible.is_empty() {
            self.state = PipelineState::Showing;
        } else {
            self.state = PipelineState::Watching;
        }
    }

    fn refresh_panel(&mut self, actions: &mut Vec<PipelineAction>) {
        let panel = self.panel_content();
        match (&panel, &self.last_shown) {
            (None, None) => {}
            (None, Some(_)) => {
                self.last_shown = None;
                actions.push(PipelineAction::Hide);
            }
            (Some(panel), Some(previous)) if panel == previous => {}
            (Some(panel), _) => {
                self.last_shown = Some(panel.clone());
                actions.push(PipelineAction::ShowPanel(panel.clone()));
            }
        }
    }

    fn panel_content(&self) -> Option<PanelContent> {
        let mut entries = Vec::with_capacity(self.visible.len());
        let mut renderable = false;
        let newest = self
            .visible
            .iter()
            .rev()
            .copied()
            .find(|seq| self.line(*seq).is_some_and(|line| line.displayed));
        for &seq in &self.visible {
            let Some(line) = self.line(seq) else {
                continue;
            };
            if !line.displayed {
                continue;
            }
            let is_current = newest == Some(seq);
            let entry = match line.state {
                LineState::Ready => {
                    renderable = true;
                    let text = line.translation.clone().unwrap_or_default();
                    if is_current {
                        PanelEntry::current(text)
                    } else {
                        PanelEntry::previous(text)
                    }
                }
                LineState::Failed => {
                    renderable = true;
                    if let Some(partial) = line
                        .partial
                        .as_deref()
                        .map(visible_partial_translation)
                        .filter(|text| !text.is_empty())
                    {
                        PanelEntry::provisional(partial)
                    } else {
                        let text = "⚠".to_owned();
                        if is_current {
                            PanelEntry::current(text)
                        } else {
                            PanelEntry::previous(text)
                        }
                    }
                }
                LineState::Pending => {
                    if let Some(partial) = line
                        .partial
                        .as_deref()
                        .map(visible_partial_translation)
                        .filter(|text| !text.is_empty())
                    {
                        renderable = true;
                        PanelEntry::provisional(partial)
                    } else {
                        if self.config.placeholder != PlaceholderMode::None {
                            renderable = true;
                        }
                        PanelEntry::pending(line.source.clone())
                    }
                }
            };
            entries.push(entry);
        }
        if entries.is_empty() || !renderable {
            return None;
        }
        let entries = entries
            .into_iter()
            .map(|entry| {
                let text = filter_rendered_lines(entry.text()).unwrap_or_default();
                PanelEntry::new(text, entry.kind(), entry.is_placeholder())
            })
            .collect();
        Some(PanelContent::new(entries))
    }

    fn recent_duplicate(&self, text: &str) -> Option<u64> {
        let incoming = identity_key(text);
        let mut saw_newer = false;
        let mut newer_all_provisional = true;
        for line in self.lines.iter().rev() {
            if identity_key(&line.source) == incoming {
                return (saw_newer && newer_all_provisional).then_some(line.seq);
            }
            saw_newer = true;
            if line.confirmed {
                newer_all_provisional = false;
            }
        }
        None
    }

    fn discard_provisional_tail(&mut self) -> usize {
        let mut dropped = 0;
        loop {
            let seq = match self.lines.back() {
                Some(line) if !line.confirmed => line.seq,
                _ => break,
            };
            self.remove_line(seq);
            dropped += 1;
        }
        dropped
    }

    fn discard_provisional_after(&mut self, seq: u64) -> usize {
        let mut dropped = 0;
        loop {
            let last_seq = match self.lines.back() {
                Some(line) if line.seq != seq && !line.confirmed => line.seq,
                _ => break,
            };
            self.remove_line(last_seq);
            dropped += 1;
        }
        dropped
    }

    fn line(&self, seq: u64) -> Option<&Line> {
        self.lines.iter().find(|line| line.seq == seq)
    }

    fn line_mut(&mut self, seq: u64) -> Option<&mut Line> {
        self.lines.iter_mut().find(|line| line.seq == seq)
    }

    fn has_pending_lines(&self) -> bool {
        self.lines
            .iter()
            .any(|line| line.state == LineState::Pending)
    }

    fn remove_line(&mut self, seq: u64) {
        self.lines.retain(|line| line.seq != seq);
        self.visible.retain(|queued| *queued != seq);
        self.display_queue.retain(|queued| *queued != seq);
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        self.cache.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> PipelineConfig {
        PipelineConfig {
            settle_ms: 0,
            min_text_chars: 0,
            history_slots: 2,
            min_visible_ms: 0,
            linger_ms: 0,
            ..PipelineConfig::default()
        }
    }

    fn started() -> Pipeline {
        let mut pipeline = Pipeline::new(config());
        let _ = pipeline.start();
        pipeline
    }

    fn display_one(pipeline: &mut Pipeline, text: &str, now_ms: u64) -> u64 {
        let mut actions = Vec::new();
        pipeline.handle_text(now_ms, text.to_owned(), 0.9, Language::Ja, &mut actions);
        let seq = pipeline.lines.back().expect("the new line").seq;
        pipeline.on_tick(now_ms, &mut actions);
        seq
    }

    fn started_with_filters(patterns: &[&str]) -> Pipeline {
        let mut config = config();
        config.filter_patterns = patterns
            .iter()
            .map(|pattern| (*pattern).to_owned())
            .collect();
        let mut pipeline = Pipeline::new(config);
        let _ = pipeline.start();
        pipeline
    }

    fn handle_english(pipeline: &mut Pipeline, text: &str, now_ms: u64) -> Vec<PipelineAction> {
        let mut actions = Vec::new();
        pipeline.handle_text(now_ms, text.to_owned(), 0.9, Language::En, &mut actions);
        pipeline.on_tick(now_ms, &mut actions);
        actions
    }

    fn translated_source(actions: &[PipelineAction]) -> Option<&str> {
        actions.iter().find_map(|action| match action {
            PipelineAction::Translate { request, .. } => Some(request.source_text()),
            _ => None,
        })
    }

    #[test]
    fn a_custom_filter_removes_a_plate_before_translation() {
        let mut pipeline = started_with_filters(&[r"(?i)\b[A-Z]{2}\s?\d{4}\b"]);
        let actions = handle_english(&mut pipeline, "GET IN THE CAR LC 5241", 0);

        assert_eq!(
            pipeline.lines.back().map(|line| line.source.as_str()),
            Some("GET IN THE CAR")
        );
        assert_eq!(translated_source(&actions), Some("GET IN THE CAR"));
        assert_eq!(pipeline.diagnostics.filter_fragments_removed, 1);
        assert_eq!(pipeline.diagnostics.filtered_text_ignored, 0);
    }

    #[test]
    fn a_custom_filter_emptied_recognition_creates_no_line_or_request() {
        let mut pipeline = started_with_filters(&[r"(?i)\b[A-Z]{2}\s?\d{4}\b"]);
        let actions = handle_english(&mut pipeline, "LC 5241", 0);

        assert!(pipeline.lines.is_empty());
        assert!(pipeline.visible.is_empty());
        assert!(pipeline.display_queue.is_empty());
        assert_eq!(translated_source(&actions), None);
        assert_eq!(pipeline.diagnostics.filter_fragments_removed, 1);
        assert_eq!(pipeline.diagnostics.filtered_text_ignored, 1);
        assert_eq!(pipeline.diagnostics.last_skip_reason, Some("filtered"));
    }

    #[test]
    fn a_custom_filter_emptied_recognition_discards_a_provisional_line() {
        let mut pipeline = started_with_filters(&[r"(?i)\b[A-Z]{2}\s?\d{4}\b"]);
        let mut actions = Vec::new();
        pipeline.handle_text(
            0,
            "Hello there, friend".to_owned(),
            0.9,
            Language::En,
            &mut actions,
        );
        assert_eq!(pipeline.lines.len(), 1);

        pipeline.handle_text(1, "LC 5241".to_owned(), 0.9, Language::En, &mut actions);

        assert!(pipeline.lines.is_empty());
        assert_eq!(pipeline.diagnostics.transient_lines_dropped, 1);
        assert_eq!(pipeline.diagnostics.filtered_text_ignored, 1);
    }

    #[test]
    fn a_custom_filter_emptied_recognition_starts_history_linger() {
        let mut pipeline = started_with_filters(&[r"(?i)\b[A-Z]{2}\s?\d{4}\b"]);
        pipeline.config.linger_ms = 100;
        let mut actions = Vec::new();
        pipeline.handle_text(
            0,
            "Hello there, friend".to_owned(),
            0.9,
            Language::En,
            &mut actions,
        );
        pipeline.on_tick(0, &mut actions);
        assert!(pipeline.source_present);

        pipeline.handle_text(1, "LC 5241".to_owned(), 0.9, Language::En, &mut actions);

        assert!(!pipeline.source_present);
        assert!(pipeline.linger_deadline.is_some());
    }

    #[test]
    fn a_custom_filter_change_applies_to_later_recognitions() {
        let mut pipeline = started();
        assert!(pipeline.filters.is_empty());

        let mut config = config();
        config.filter_patterns = vec![r"(?i)\b[A-Z]{2}\s?\d{4}\b".into()];
        let _ = pipeline.handle(PipelineEvent::SettingsChanged { now_ms: 0, config });
        let actions = handle_english(&mut pipeline, "GET IN THE CAR LC 5241", 0);
        assert_eq!(
            pipeline.lines.back().map(|line| line.source.as_str()),
            Some("GET IN THE CAR")
        );
        assert_eq!(translated_source(&actions), Some("GET IN THE CAR"));
    }

    #[test]
    fn an_invalid_custom_filter_does_not_disable_valid_patterns() {
        let mut pipeline = started_with_filters(&["(unclosed", r"\bHUD\b"]);
        let actions = handle_english(&mut pipeline, "HUD Ready?", 0);

        assert_eq!(
            pipeline.lines.back().map(|line| line.source.as_str()),
            Some("Ready?")
        );
        assert_eq!(translated_source(&actions), Some("Ready?"));
        assert_eq!(pipeline.filters.len(), 1);
    }

    #[test]
    fn custom_filters_run_before_the_minimum_length_check() {
        let mut config = config();
        config.min_text_chars = 10;
        config.filter_patterns = vec![r"(?i)\b[A-Z]{2}\s?\d{4}\b".into()];
        let mut pipeline = Pipeline::new(config);
        let _ = pipeline.start();

        let actions = handle_english(&mut pipeline, "LC 5241 Hi", 0);

        assert!(pipeline.lines.is_empty());
        assert_eq!(translated_source(&actions), None);
        assert_eq!(pipeline.diagnostics.filter_fragments_removed, 1);
        assert_eq!(pipeline.diagnostics.short_text_ignored, 1);
        assert_eq!(pipeline.diagnostics.last_skip_reason, Some("short"));
    }

    #[test]
    fn a_visible_line_is_marked_displayed_and_cannot_be_reenqueued() {
        let mut pipeline = started();
        let seq = display_one(&mut pipeline, "Первая длинная строка", 0);
        assert!(pipeline.visible.contains(&seq));
        assert!(pipeline.line(seq).is_some_and(|line| line.displayed));

        pipeline.visible.clear();
        let mut actions = Vec::new();
        pipeline.enqueue_display(seq, 1, &mut actions);

        assert!(!pipeline.visible.contains(&seq));
        assert!(!pipeline.display_queue.contains(&seq));
    }

    #[test]
    fn draining_skips_an_already_displayed_sequence() {
        let mut pipeline = started();
        let seq = display_one(&mut pipeline, "Первая длинная строка", 0);
        pipeline.visible.clear();
        pipeline.display_queue.push_back(seq);

        let mut actions = Vec::new();
        pipeline.pump_display(0, &mut actions);

        assert!(!pipeline.visible.contains(&seq));
    }

    #[test]
    fn removing_a_line_purges_its_visible_slot() {
        let mut pipeline = started();
        let seq = display_one(&mut pipeline, "Первая длинная строка", 0);
        assert!(pipeline.visible.contains(&seq));

        pipeline.remove_line(seq);

        assert!(!pipeline.visible.contains(&seq));
        assert!(pipeline.line(seq).is_none());
    }

    #[test]
    fn a_visible_entry_without_the_displayed_marker_is_not_rendered() {
        let mut pipeline = started();
        let seq = display_one(&mut pipeline, "Первая длинная строка", 0);
        if let Some(line) = pipeline.line_mut(seq) {
            line.displayed = false;
        }

        assert!(pipeline.panel_content().is_none());
    }

    #[test]
    fn a_displayed_line_emits_a_history_record() {
        let mut pipeline = started();
        let mut actions = Vec::new();
        pipeline.handle_text(
            0,
            "Первая длинная строка".to_owned(),
            0.9,
            Language::Ja,
            &mut actions,
        );
        let seq = pipeline.lines.back().expect("line").seq;
        pipeline.on_tick(0, &mut actions);

        let entry = actions
            .iter()
            .find_map(|action| match action {
                PipelineAction::History(HistoryEvent::Displayed { seq: s, entry }) if *s == seq => {
                    Some(entry)
                }
                _ => None,
            })
            .expect("displayed history record");
        assert_eq!(entry.source(), "Первая длинная строка");
        assert_eq!(entry.translation(), None);
        assert!(!entry.is_failed());
    }

    #[test]
    fn a_finished_translation_emits_a_history_update() {
        let mut pipeline = started();
        let mut actions = Vec::new();
        pipeline.handle_text(
            0,
            "Первая длинная строка".to_owned(),
            0.9,
            Language::Ja,
            &mut actions,
        );
        pipeline.on_tick(0, &mut actions);
        let tag = actions
            .iter()
            .find_map(|action| match action {
                PipelineAction::Translate { tag, .. } => Some(*tag),
                _ => None,
            })
            .expect("translation tag");

        let actions = pipeline.handle(PipelineEvent::TranslationResult {
            now_ms: 1,
            tag,
            result: Ok("Первый перевод".into()),
            duration_ms: 5,
            engine: Some(EngineKind::OpenAi),
            fallbacks: 0,
            failures: Vec::new(),
        });

        assert!(actions.iter().any(|action| matches!(
            action,
            PipelineAction::History(HistoryEvent::Translated { seq, translation })
                if *seq == tag.seq && translation == "Первый перевод"
        )));
    }

    #[test]
    fn a_failed_translation_emits_a_history_failure() {
        let mut pipeline = started();
        let mut actions = Vec::new();
        pipeline.handle_text(
            0,
            "Первая длинная строка".to_owned(),
            0.9,
            Language::Ja,
            &mut actions,
        );
        pipeline.on_tick(0, &mut actions);
        let tag = actions
            .iter()
            .find_map(|action| match action {
                PipelineAction::Translate { tag, .. } => Some(*tag),
                _ => None,
            })
            .expect("translation tag");

        let actions = pipeline.handle(PipelineEvent::TranslationResult {
            now_ms: 1,
            tag,
            result: Err(TranslationError::Timeout),
            duration_ms: 5,
            engine: Some(EngineKind::OpenAi),
            fallbacks: 0,
            failures: Vec::new(),
        });

        assert!(actions.iter().any(|action| matches!(
            action,
            PipelineAction::History(HistoryEvent::Failed { seq }) if *seq == tag.seq
        )));
    }

    #[test]
    fn a_truncated_stream_is_not_ready_or_cached() {
        let mut pipeline = started();
        let mut actions = Vec::new();
        pipeline.handle_text(
            0,
            "Первая длинная строка".to_owned(),
            0.9,
            Language::Ja,
            &mut actions,
        );
        pipeline.on_tick(0, &mut actions);
        let tag = actions
            .iter()
            .find_map(|action| match action {
                PipelineAction::Translate { tag, .. } => Some(*tag),
                _ => None,
            })
            .expect("translation tag");

        pipeline.handle(PipelineEvent::TranslationDelta {
            now_ms: 1,
            tag,
            text: "Перв".into(),
            elapsed_ms: 1,
        });
        let actions = pipeline.handle(PipelineEvent::TranslationResult {
            now_ms: 2,
            tag,
            result: Err(TranslationError::Provider(
                "the stream ended before its completion signal".into(),
            )),
            duration_ms: 2,
            engine: None,
            fallbacks: 0,
            failures: Vec::new(),
        });

        let line = pipeline.line(tag.seq).expect("line");
        assert_eq!(line.state, LineState::Failed);
        assert!(line.translation.is_none());
        assert!(pipeline.cache().is_empty());
        assert!(actions.iter().any(|action| matches!(
            action,
            PipelineAction::Status(StatusEvent::Error {
                stage: Stage::Translation,
                ..
            })
        )));
    }

    #[test]
    fn a_result_for_a_removed_but_displayed_line_emits_a_history_update() {
        let mut pipeline = started();
        let mut actions = Vec::new();
        pipeline.handle_text(
            0,
            "Первая длинная строка".to_owned(),
            0.9,
            Language::Ja,
            &mut actions,
        );
        let seq = pipeline.lines.back().expect("line").seq;
        pipeline.on_tick(0, &mut actions);
        let tag = actions
            .iter()
            .find_map(|action| match action {
                PipelineAction::Translate { tag, .. } => Some(*tag),
                _ => None,
            })
            .expect("translation tag");
        assert!(pipeline.visible.contains(&seq));

        pipeline.remove_line(seq);
        let actions = pipeline.handle(PipelineEvent::TranslationResult {
            now_ms: 1,
            tag,
            result: Ok("Поздний перевод".into()),
            duration_ms: 5,
            engine: Some(EngineKind::OpenAi),
            fallbacks: 0,
            failures: Vec::new(),
        });

        assert!(actions.iter().any(|action| matches!(
            action,
            PipelineAction::History(HistoryEvent::Translated { seq: updated, translation })
                if *updated == seq && translation == "Поздний перевод"
        )));
    }

    #[test]
    fn a_queued_translation_is_carried_into_the_display_event() {
        let mut config = config();
        config.max_in_flight = 5;
        let mut pipeline = Pipeline::new(config);
        let _ = pipeline.start();
        let mut actions = Vec::new();
        let mut tags = Vec::new();
        for (index, text) in [
            "こんにちは、旅人よ。",
            "この先は危険な森だ。",
            "準備はできているか？",
        ]
        .iter()
        .enumerate()
        {
            pipeline.handle_text(
                index as u64,
                (*text).to_owned(),
                0.9,
                Language::Ja,
                &mut actions,
            );
            pipeline.on_tick(index as u64, &mut actions);
            tags.push(
                actions
                    .iter()
                    .rev()
                    .find_map(|action| match action {
                        PipelineAction::Translate { tag, .. } => Some(*tag),
                        _ => None,
                    })
                    .expect("translation tag"),
            );
        }

        pipeline.handle_text(
            3,
            "私はまだ迷っている。".to_owned(),
            0.9,
            Language::Ja,
            &mut actions,
        );
        pipeline.on_tick(3, &mut actions);
        assert_eq!(pipeline.display_queue.len(), 1);
        let queued = tags.last().copied().expect("third tag");
        let fourth_tag = actions
            .iter()
            .rev()
            .find_map(|action| match action {
                PipelineAction::Translate { tag, .. } => Some(*tag),
                _ => None,
            })
            .expect("fourth translation tag");
        assert_ne!(queued.seq, fourth_tag.seq);

        pipeline.handle(PipelineEvent::TranslationResult {
            now_ms: 4,
            tag: fourth_tag,
            result: Ok("Четвёртый перевод".into()),
            duration_ms: 5,
            engine: Some(EngineKind::OpenAi),
            fallbacks: 0,
            failures: Vec::new(),
        });

        let actions = pipeline.handle(PipelineEvent::TranslationResult {
            now_ms: 5,
            tag: tags[0],
            result: Ok("Первый перевод".into()),
            duration_ms: 5,
            engine: Some(EngineKind::OpenAi),
            fallbacks: 0,
            failures: Vec::new(),
        });
        let displayed = actions
            .iter()
            .find_map(|action| match action {
                PipelineAction::History(HistoryEvent::Displayed { seq, entry })
                    if *seq == fourth_tag.seq =>
                {
                    Some(entry)
                }
                _ => None,
            })
            .expect("fourth line displayed");
        assert_eq!(displayed.translation(), Some("Четвёртый перевод"));
    }

    #[test]
    fn filtered_text_emits_no_history_record() {
        let mut pipeline = started_with_filters(&[r"(?i)\b[A-Z]{2}\s?\d{4}\b"]);
        let actions = handle_english(&mut pipeline, "LC 5241", 0);

        assert!(
            !actions
                .iter()
                .any(|action| matches!(action, PipelineAction::History(_)))
        );
    }

    #[test]
    fn hud_text_never_starts_a_dialogue_line() {
        let mut pipeline = started();
        let mut actions = Vec::new();

        pipeline.handle_text(0, "LC5241".to_owned(), 0.99, Language::En, &mut actions);

        assert!(pipeline.lines.is_empty());
        assert_eq!(pipeline.diagnostics.non_dialogue_ignored, 1);
        assert_eq!(pipeline.diagnostics.last_skip_reason, Some("not-dialogue"));
    }
}
