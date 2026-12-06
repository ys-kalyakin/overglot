use overglot_app::pipeline::idle::IdleParams;
use overglot_app::pipeline::state::{
    Diagnostics, Pipeline, PipelineAction, PipelineConfig, PipelineEvent, PipelineState,
    TranslationTag,
};
use overglot_core::{
    AdvanceMode, EngineKind, Frame, InPlaceGrouping, Language, OcrBlock, OcrError, OcrOutcome,
    OverlayMode, OverlayStyle, PanelContent, PixelRect, PlaceholderMode, Region, Stage,
    StatusEvent, TranslationError, TranslationStyle,
};
use overglot_overlay::layout::{PanelLayout, render_panel};
use overglot_translation::cache::{
    CacheKey, FuzzyLookupConfig, PersistentCacheConfig, TranslationCache,
};

fn config() -> PipelineConfig {
    PipelineConfig {
        overlay_mode: OverlayMode::Panel,
        in_place_grouping: InPlaceGrouping::Background,
        settle_ms: 500,
        growth_settle_ms: 1000,
        similarity: 0.85,
        linger_ms: 2500,
        previous_alpha: 0.5,
        min_text_chars: 0,
        ocr_enhance_contrast: false,
        filter_patterns: Vec::new(),
        context_lines: 3,
        min_context_chars: 20,
        target_language: "ru".into(),
        game_notes: String::new(),
        translation_style: TranslationStyle::Neutral,
        engines: vec![overglot_app::pipeline::state::EngineSlot {
            kind: overglot_core::EngineKind::OpenAi,
            identity: "deepseek".into(),
            model: "deepseek-flash".into(),
        }],
        bergamot_packages: Vec::new(),
        advance_mode: AdvanceMode::Auto,
        min_visible_ms: 0,
        max_pending_lines: 12,
        history_slots: 2,
        slot_lines: 2,
        placeholder: PlaceholderMode::Source,
        max_in_flight: 3,
        idle: Default::default(),
    }
}

fn idle_config() -> PipelineConfig {
    let mut config = config();
    config.idle = IdleParams {
        enabled: true,
        ..IdleParams::default()
    };
    config
}

fn instant_config() -> PipelineConfig {
    PipelineConfig {
        settle_ms: 0,
        growth_settle_ms: 0,
        ..config()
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

fn plate_frame(width: u32, height: u32, base: [u8; 3], plates: &[(PixelRect, [u8; 3])]) -> Frame {
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let color = plates
                .iter()
                .rev()
                .find(|(rect, _)| {
                    x >= rect.x() && x < rect.right() && y >= rect.y() && y < rect.bottom()
                })
                .map(|(_, color)| *color)
                .unwrap_or(base);
            rgba.extend_from_slice(&[color[0], color[1], color[2], 255]);
        }
    }
    Frame::new(1, 1, width, height, rgba).unwrap()
}

fn text_outcome(text: &str) -> OcrOutcome {
    OcrOutcome::from_text(text, 0.9, Language::Ja).unwrap()
}

fn band_text_outcome(text: &str) -> OcrOutcome {
    text_outcome(text).with_blocks(vec![
        OcrBlock::new(text, 0.9, PixelRect::new(10, 80, 180, 40).unwrap()).unwrap(),
    ])
}

fn band_frame(seed: u8) -> Frame {
    plate_frame(200, 200, [seed; 3], &[])
}

struct Harness {
    pipeline: Pipeline,
    now: u64,
    ocr_generation: u64,
    tags: Vec<TranslationTag>,
}

impl Harness {
    fn new() -> Self {
        Self::with_config(config())
    }

    fn with_config(config: PipelineConfig) -> Self {
        Self::with_cache(config, TranslationCache::new(256))
    }

    fn with_cache(config: PipelineConfig, cache: TranslationCache) -> Self {
        let mut pipeline = Pipeline::with_cache(config, cache);
        let _ = pipeline.start();
        Self {
            pipeline,
            now: 0,
            ocr_generation: 0,
            tags: Vec::new(),
        }
    }

    fn handle(&mut self, event: PipelineEvent) -> Vec<PipelineAction> {
        let actions = self.pipeline.handle(event);
        for action in &actions {
            match action {
                PipelineAction::RunOcr { generation, .. } => self.ocr_generation = *generation,
                PipelineAction::Translate { tag, .. } => self.tags.push(*tag),
                _ => {}
            }
        }
        actions
    }

    fn frame(&mut self, seed: u8) -> Vec<PipelineAction> {
        let now = self.now;
        self.handle(PipelineEvent::Frame {
            now_ms: now,
            frame: frame(seed),
        })
    }

    fn frame_rgba(&mut self, frame: Frame) -> Vec<PipelineAction> {
        let now = self.now;
        self.handle(PipelineEvent::Frame { now_ms: now, frame })
    }

    fn ocr(&mut self, outcome: Result<OcrOutcome, OcrError>) -> Vec<PipelineAction> {
        let now = self.now;
        let generation = self.ocr_generation;
        self.handle(PipelineEvent::OcrResult {
            now_ms: now,
            generation,
            outcome,
            duration_ms: 120,
        })
    }

    fn text(&mut self, text: &str) -> Vec<PipelineAction> {
        self.ocr(Ok(text_outcome(text)))
    }

    fn tick(&mut self, delta_ms: u64) -> Vec<PipelineAction> {
        self.now += delta_ms;
        let now = self.now;
        self.handle(PipelineEvent::Tick { now_ms: now })
    }

    fn tag(&self, seq: u64, revision: u64) -> TranslationTag {
        *self
            .tags
            .iter()
            .rev()
            .find(|tag| tag.seq == seq && tag.revision == revision)
            .unwrap_or_else(|| panic!("no translation tag for {seq}:{revision}"))
    }

    fn last_tag(&self) -> TranslationTag {
        *self.tags.last().expect("no translation in flight")
    }

    fn translation_delta(&mut self, tag: TranslationTag, text: &str) -> Vec<PipelineAction> {
        let now = self.now;
        self.handle(PipelineEvent::TranslationDelta {
            now_ms: now,
            tag,
            text: text.into(),
            elapsed_ms: 30,
        })
    }

    fn translation_ok(&mut self, tag: TranslationTag, text: &str) -> Vec<PipelineAction> {
        let now = self.now;
        self.handle(PipelineEvent::TranslationResult {
            now_ms: now,
            tag,
            result: Ok(text.into()),
            duration_ms: 80,
            engine: Some(overglot_core::EngineKind::OpenAi),
            fallbacks: 0,
            failures: Vec::new(),
        })
    }

    fn translation_failed(
        &mut self,
        tag: TranslationTag,
        error: TranslationError,
    ) -> Vec<PipelineAction> {
        self.translation_result_meta(
            tag,
            Err(error),
            Some(overglot_core::EngineKind::OpenAi),
            0,
            Vec::new(),
        )
    }

    /// Delivers a finished result with explicit engine metadata, like the
    /// service reports a chain attempt.
    fn translation_result_meta(
        &mut self,
        tag: TranslationTag,
        result: Result<String, TranslationError>,
        engine: Option<overglot_core::EngineKind>,
        fallbacks: u32,
        failures: Vec<overglot_app::translation_service::EngineFailure>,
    ) -> Vec<PipelineAction> {
        let now = self.now;
        self.handle(PipelineEvent::TranslationResult {
            now_ms: now,
            tag,
            result,
            duration_ms: 80,
            engine,
            fallbacks,
            failures,
        })
    }

    fn settings(&mut self, config: PipelineConfig) -> Vec<PipelineAction> {
        let now = self.now;
        self.handle(PipelineEvent::SettingsChanged {
            now_ms: now,
            config,
        })
    }

    fn panel<'a>(&self, actions: &'a [PipelineAction]) -> Option<&'a PanelContent> {
        actions.iter().rev().find_map(|action| match action {
            PipelineAction::ShowPanel(panel) => Some(panel),
            _ => None,
        })
    }
}

fn has_hide(actions: &[PipelineAction]) -> bool {
    actions
        .iter()
        .any(|action| matches!(action, PipelineAction::Hide))
}

fn has_cancel_all(actions: &[PipelineAction]) -> bool {
    actions
        .iter()
        .any(|action| matches!(action, PipelineAction::CancelAllTranslations))
}

fn cancel_for(actions: &[PipelineAction], seq: u64, revision: u64) -> bool {
    actions.iter().any(|action| {
        matches!(
            action,
            PipelineAction::CancelTranslation {
                seq: cancelled_seq,
                revision: cancelled_revision,
            } if *cancelled_seq == seq && *cancelled_revision == revision
        )
    })
}

fn translate_actions(actions: &[PipelineAction]) -> usize {
    actions
        .iter()
        .filter(|action| matches!(action, PipelineAction::Translate { .. }))
        .count()
}

fn translate_source(actions: &[PipelineAction]) -> Option<String> {
    actions.iter().find_map(|action| match action {
        PipelineAction::Translate { request, .. } => Some(request.source_text().to_owned()),
        _ => None,
    })
}

fn first_cache_key(actions: &[PipelineAction]) -> CacheKey {
    actions
        .iter()
        .find_map(|action| match action {
            PipelineAction::Translate { keys, .. } => Some(keys[0].clone()),
            _ => None,
        })
        .expect("a translation request carries a cache key")
}

fn panel_texts(panel: &PanelContent) -> Vec<String> {
    panel
        .entries()
        .iter()
        .map(|entry| entry.text().to_owned())
        .collect()
}

#[test]
fn state_machine_reaches_showing() {
    let mut h = Harness::new();
    assert_eq!(h.pipeline.state(), PipelineState::Watching);

    let actions = h.frame(0);
    assert_eq!(translate_actions(&actions), 0);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );

    let actions = h.text("こんにちは世界です");
    assert_eq!(h.pipeline.state(), PipelineState::Settling);
    assert_eq!(translate_actions(&actions), 0);

    let actions = h.tick(499);
    assert_eq!(translate_actions(&actions), 0);
    assert_eq!(h.pipeline.state(), PipelineState::Settling);

    let actions = h.tick(1);
    assert_eq!(translate_actions(&actions), 1);
    assert_eq!(h.pipeline.state(), PipelineState::Translating);
    let panel = h.panel(&actions).expect("pending placeholder panel");
    assert_eq!(panel_texts(panel), ["こんにちは世界です"]);
    assert!(panel.current().unwrap().is_placeholder());

    let tag = h.last_tag();
    let actions = h.translation_ok(tag, "Привет, мир");
    let panel = h.panel(&actions).expect("translated panel");
    assert_eq!(panel_texts(panel), ["Привет, мир"]);
    assert_eq!(h.pipeline.state(), PipelineState::Showing);
}

#[test]
fn pause_during_translation_hides_and_discards_the_result() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    assert_eq!(h.pipeline.state(), PipelineState::Translating);
    let tag = h.last_tag();

    let actions = h.handle(PipelineEvent::Pause { now_ms: h.now });
    assert_eq!(h.pipeline.state(), PipelineState::Paused);
    assert!(has_hide(&actions));
    assert!(has_cancel_all(&actions));
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::Status(StatusEvent::Paused)))
    );

    let actions = h.translation_ok(tag, "поздний перевод");
    assert!(h.panel(&actions).is_none());
    assert_eq!(h.pipeline.state(), PipelineState::Paused);
    assert!(h.pipeline.diagnostics().late_results >= 1);
}

#[test]
fn ocr_failure_is_reported_and_later_frames_recover() {
    let mut h = Harness::new();
    h.frame(0);
    let error = OcrError::Inference("boom".into());
    let actions = h.ocr(Err(error.clone()));
    assert_eq!(
        h.pipeline.state(),
        PipelineState::Error {
            stage: Stage::Ocr,
            message: error.to_string()
        }
    );
    assert!(actions.iter().any(|a| matches!(
        a,
        PipelineAction::Status(StatusEvent::Error {
            stage: Stage::Ocr,
            ..
        })
    )));

    h.frame(50);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    let actions = h.translation_ok(tag, "Привет, мир");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Привет, мир".to_owned()])
    );
}

#[test]
fn source_end_hides_and_reports_capture_loss() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_ok(tag, "Привет");
    let actions = h.handle(PipelineEvent::SourceEnded { now_ms: h.now });
    assert!(has_hide(&actions));
    assert!(matches!(
        h.pipeline.state(),
        PipelineState::Error {
            stage: Stage::Capture,
            ..
        }
    ));
    assert!(actions.iter().any(|a| matches!(
        a,
        PipelineAction::Status(StatusEvent::Error {
            stage: Stage::Capture,
            ..
        })
    )));
}

#[test]
fn instant_subtitle_waits_for_the_settle_timer() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    assert_eq!(translate_actions(&h.tick(499)), 0);
    assert_eq!(translate_actions(&h.tick(1)), 1);
}

#[test]
fn zero_settle_confirms_on_the_next_tick() {
    let mut h = Harness::with_config(PipelineConfig {
        settle_ms: 0,
        ..config()
    });
    h.frame(0);
    h.text("こんにちは世界です");
    assert_eq!(translate_actions(&h.tick(1)), 1);
}

#[test]
fn zero_growth_settle_confirms_a_grown_line_on_the_next_tick() {
    let mut h = Harness::with_config(PipelineConfig {
        settle_ms: 0,
        growth_settle_ms: 0,
        ..config()
    });
    h.frame(0);
    h.text("こんにちは");
    assert_eq!(translate_actions(&h.tick(1)), 1);
    h.text("こんにちは、世界");
    assert_eq!(translate_actions(&h.tick(1)), 1);
}

#[test]
fn a_streamed_delta_updates_the_pending_slot_provisionally() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    assert_eq!(translate_actions(&h.tick(500)), 1);
    let tag = h.last_tag();

    let actions = h.translation_delta(tag, "При");
    let panel = h.panel(&actions).expect("partial panel");
    let current = panel.current().expect("current entry");
    assert_eq!(current.text(), "При");
    assert!(!current.is_placeholder());
    assert_eq!(h.pipeline.diagnostics().translation_partial_updates, 1);
    assert_eq!(h.pipeline.diagnostics().translation_ttft_ms, Some(30));
}

#[test]
fn a_streamed_opening_subtitle_tag_is_not_shown() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();

    let actions = h.translation_delta(tag, "<subtitle>");
    if let Some(panel) = h.panel(&actions) {
        assert!(
            !panel_texts(panel)
                .iter()
                .any(|text| text.contains("subtitle")),
            "the opening tag alone must never reach the panel"
        );
    }

    h.tick(60);
    let actions = h.translation_delta(tag, "При");
    let panel = h.panel(&actions).expect("partial panel");
    let current = panel.current().expect("current entry");
    assert_eq!(current.text(), "При");
    assert!(!current.is_placeholder());
}

#[test]
fn a_split_subtitle_tag_never_reaches_the_panel() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();

    h.translation_delta(tag, "<sub");
    h.tick(60);
    let actions = h.translation_delta(tag, "title>При");
    let panel = h.panel(&actions).expect("partial panel");
    let current = panel.current().expect("current entry");
    assert_eq!(current.text(), "При");
    assert!(!current.is_placeholder());
}

#[test]
fn the_final_translation_replaces_the_partial_and_becomes_ready() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_delta(tag, "При");

    let actions = h.translation_ok(tag, "Привет, мир.");
    let panel = h.panel(&actions).expect("final panel");
    let current = panel.current().expect("current entry");
    assert_eq!(current.text(), "Привет, мир.");
    assert!(!current.is_placeholder());
    assert_eq!(h.pipeline.diagnostics().lines_translated, 1);

    let stale = h.translation_delta(tag, "не должно появиться");
    assert!(h.panel(&stale).is_none_or(|panel| {
        panel
            .current()
            .is_some_and(|entry| entry.text() == "Привет, мир.")
    }));
}

#[test]
fn a_stream_failure_keeps_the_last_partial_visible() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_delta(tag, "При");

    let actions = h.translation_failed(tag, TranslationError::Provider("stream failed".into()));
    assert!(!has_hide(&actions));
    if let Some(panel) = h.panel(&actions) {
        assert_eq!(
            panel.current().map(|entry| entry.text()),
            Some("При"),
            "a failure must not replace the partial with a warning"
        );
    }
    assert_eq!(h.pipeline.diagnostics().translation_stream_failures, 1);
    assert_eq!(h.pipeline.diagnostics().lines_translated, 0);
}

#[test]
fn stale_deltas_for_an_old_revision_are_ignored() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let old_tag = h.last_tag();

    h.text("こんにちは世界です、本当に");
    h.tick(1000);
    let new_tag = h.last_tag();
    assert_ne!(old_tag.revision, new_tag.revision);

    let stale = h.translation_delta(old_tag, "старый");
    assert!(h.panel(&stale).is_none());

    let fresh = h.translation_delta(new_tag, "новый");
    assert_eq!(
        h.panel(&fresh)
            .and_then(|panel| panel.current().map(|entry| entry.text().to_owned())),
        Some("новый".to_owned())
    );
}

#[test]
fn typewriter_growth_translates_the_completed_line_once() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは");
    let mut total = 0;
    total += translate_actions(&h.tick(300));

    h.text("こんにちは、世界");
    total += translate_actions(&h.tick(600));

    h.text("こんにちは、世界です。");
    total += translate_actions(&h.tick(499));
    assert_eq!(total, 0, "prefixes must not be translated");
    assert_eq!(translate_actions(&h.tick(1)), 1);
    assert_eq!(h.pipeline.state(), PipelineState::Translating);
    let tag = h.last_tag();
    let actions = h.translation_ok(tag, "Привет, мир.");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Привет, мир.".to_owned()])
    );
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 1);
}

#[test]
fn noisy_typewriter_growth_keeps_one_line() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界");
    h.tick(500);
    let first_tag = h.last_tag();
    h.translation_ok(first_tag, "Привет, мир");

    h.text("こんにちわ世界です");
    let actions = h.tick(1000);
    assert_eq!(translate_actions(&actions), 1);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 1);
    let tag = h.last_tag();
    assert_eq!(tag.seq, first_tag.seq);
    assert_eq!(tag.revision, first_tag.revision + 1);

    let actions = h.translation_ok(tag, "Привет, мир!");
    let panel = h.panel(&actions).expect("panel");
    assert_eq!(panel_texts(panel), ["Привет, мир!"]);
}

#[test]
fn a_new_line_keeps_the_previous_translation_visible() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_ok(tag, "Привет");
    assert_eq!(h.pipeline.state(), PipelineState::Showing);

    h.frame(100);
    let actions = h.text("さようなら世界です");
    assert!(!has_hide(&actions), "the panel must stay visible");
    assert_eq!(h.pipeline.state(), PipelineState::Settling);

    let actions = h.tick(500);
    let panel = h.panel(&actions).expect("panel with the new pending line");
    assert_eq!(panel_texts(panel), ["Привет", "さようなら世界です"]);
    assert!(!panel.entries()[0].is_placeholder());
    assert!(panel.entries()[1].is_placeholder());
    assert_eq!(translate_actions(&actions), 1);
}

#[test]
fn linger_keeps_the_last_translation_then_hides_it() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_ok(tag, "Привет");
    h.frame(120);

    let actions = h.ocr(Ok(OcrOutcome::NoText));
    assert!(!has_hide(&actions));
    assert_eq!(translate_actions(&actions), 0);

    let actions = h.tick(2499);
    assert!(!has_hide(&actions));
    let actions = h.tick(1);
    assert!(has_hide(&actions));
    assert_eq!(h.pipeline.state(), PipelineState::Watching);
}

#[test]
fn repeated_no_text_does_not_restart_the_linger_timer() {
    let mut h = Harness::with_config(PipelineConfig {
        linger_ms: 1000,
        ..config()
    });
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_ok(tag, "Привет");

    assert!(!has_hide(&h.ocr(Ok(OcrOutcome::NoText))));
    assert!(!has_hide(&h.tick(500)));
    // The game keeps rendering changed frames behind the empty subtitle
    // region, so OCR returns NoText again. This must not extend the linger.
    assert!(!has_hide(&h.ocr(Ok(OcrOutcome::NoText))));
    assert!(has_hide(&h.tick(500)));
    assert_eq!(h.pipeline.state(), PipelineState::Watching);
}

#[test]
fn zero_linger_hides_immediately() {
    let mut h = Harness::with_config(PipelineConfig {
        linger_ms: 0,
        ..config()
    });
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_ok(tag, "Привет");
    h.frame(120);
    let actions = h.ocr(Ok(OcrOutcome::NoText));
    assert!(has_hide(&actions));
    assert_eq!(h.pipeline.state(), PipelineState::Watching);
}

#[test]
fn pending_lines_are_not_hidden_by_linger() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    h.frame(120);
    h.ocr(Ok(OcrOutcome::NoText));
    assert!(!has_hide(&h.tick(2500)));

    // The late translation is still displayed, then a fresh linger runs.
    let actions = h.translation_ok(tag, "Привет");
    let panel = h.panel(&actions).expect("late translation panel");
    assert_eq!(panel_texts(panel), ["Привет"]);
    assert!(!has_hide(&h.tick(2499)));
    assert!(has_hide(&h.tick(1)));
}

#[test]
fn a_displayed_pending_dots_slot_survives_linger_and_fills_in_place() {
    let mut h = Harness::with_config(PipelineConfig {
        placeholder: PlaceholderMode::Dots,
        linger_ms: 1000,
        ..config()
    });
    h.frame(0);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    let panel = h.panel(&actions).expect("pending panel");
    assert_eq!(panel.len(), 1);
    assert!(panel.current().unwrap().is_placeholder());
    let tag = h.last_tag();

    assert!(!has_hide(&h.ocr(Ok(OcrOutcome::NoText))));
    assert!(!has_hide(&h.tick(1000)));

    // Streamed updates for the same line keep one reserved slot.
    let actions = h.translation_delta(tag, "При");
    assert!(h.panel(&actions).is_none_or(|panel| panel.len() == 1));
    let actions = h.translation_delta(tag, "вет");
    assert!(h.panel(&actions).is_none_or(|panel| panel.len() == 1));

    let actions = h.translation_ok(tag, "Привет");
    let panel = h.panel(&actions).expect("translated panel");
    assert_eq!(panel.len(), 1);
    assert_eq!(panel.current().unwrap().text(), "Привет");
    assert!(!panel.current().unwrap().is_placeholder());
}

#[test]
fn a_failed_displayed_pending_line_replaces_its_placeholder_in_place() {
    let mut h = Harness::with_config(PipelineConfig {
        placeholder: PlaceholderMode::Dots,
        ..config()
    });
    h.frame(0);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    let panel = h.panel(&actions).expect("pending panel");
    assert_eq!(panel.len(), 1);
    assert!(panel.current().unwrap().is_placeholder());
    let tag = h.last_tag();

    let actions = h.translation_failed(tag, TranslationError::Timeout);
    let panel = h.panel(&actions).expect("failed panel");
    assert_eq!(panel.len(), 1);
    assert_eq!(panel.current().unwrap().text(), "⚠");
    assert!(!panel.current().unwrap().is_placeholder());
}

#[test]
fn ocr_spacing_variants_stay_one_dialogue_line() {
    let mut h = Harness::with_config(PipelineConfig {
        settle_ms: 0,
        min_visible_ms: 0,
        ..config()
    });
    let variants = [
        "Collectsixhookers and take them tothepicketlineatPortland Docks.",
        "Collectsix hookers and take them to the picketlineatPortland Docks.",
        "Collect six hookers and take them to the picketline atPortland Docks.",
    ];

    h.frame(0);
    h.text(variants[0]);
    h.tick(0);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 1);
    let requests = h.tags.len();

    for variant in &variants[1..] {
        h.text(variant);
        h.tick(0);
        assert_eq!(
            h.pipeline.diagnostics().lines_recognized,
            1,
            "OCR spacing variants must not create another dialogue line"
        );
        assert_eq!(
            h.tags.len(),
            requests,
            "OCR spacing variants must not start another translation"
        );
    }

    let actions = h.tick(1);
    if let Some(panel) = h.panel(&actions) {
        assert_eq!(panel.len(), 1, "one line identity must occupy one slot");
    }
}

#[test]
fn punctuation_variant_reuses_the_line_and_request() {
    let mut h = Harness::with_config(instant_config());
    h.frame(0);
    h.text("It's not good Sal.");
    h.tick(0);
    assert_eq!(h.tags.len(), 1);
    let tag = h.last_tag();

    let actions = h.text("It's not good Sal");
    assert_eq!(
        translate_actions(&actions),
        0,
        "a punctuation-only variant must not start another translation"
    );
    assert_eq!(h.tags.len(), 1);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 1);
    assert_eq!(h.pipeline.diagnostics().phrase_variants_suppressed, 1);
    assert_eq!(h.pipeline.diagnostics().last_skip_reason, Some("phrase"));
    let panel = h
        .panel(&actions)
        .expect("pending panel after phrase refresh");
    assert_eq!(panel_texts(panel), ["It's not good Sal"]);

    let actions = h.translation_ok(tag, "Плохо, Сэл.");
    let panel = h.panel(&actions).expect("translated panel");
    assert_eq!(panel_texts(panel), ["Плохо, Сэл."]);
    assert_eq!(h.tags.len(), 1);
}

#[test]
fn affix_variants_reuse_the_line_and_request() {
    let mut h = Harness::with_config(instant_config());
    h.frame(0);
    let source = "Eliminate more than 8 targets for a new highscore!";
    h.text(source);
    h.tick(0);
    assert_eq!(h.tags.len(), 1);
    let tag = h.last_tag();

    h.text(&format!("GIN {source}"));
    h.tick(0);
    assert_eq!(h.tags.len(), 1);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 1);
    assert_eq!(h.pipeline.diagnostics().phrase_variants_suppressed, 1);

    h.text(&format!("{source} HUD"));
    h.tick(0);
    assert_eq!(h.tags.len(), 1);
    assert_eq!(h.pipeline.diagnostics().phrase_variants_suppressed, 2);
    assert_eq!(h.pipeline.diagnostics().last_skip_reason, Some("phrase"));

    let actions = h.translation_ok(tag, "Убери больше 8 целей, чтобы побить рекорд!");
    let panel = h.panel(&actions).expect("translated panel");
    assert_eq!(
        panel_texts(panel),
        ["Убери больше 8 целей, чтобы побить рекорд!"]
    );
}

#[test]
fn digit_change_starts_a_new_translation() {
    let mut h = Harness::with_config(instant_config());
    h.frame(0);
    h.text("Only 10");
    h.tick(0);
    assert_eq!(h.tags.len(), 1);
    let first = h.last_tag();

    h.text("Only 9");
    h.tick(0);
    assert_eq!(h.tags.len(), 2);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 2);
    assert_eq!(h.pipeline.diagnostics().phrase_variants_suppressed, 0);
    assert_ne!(h.last_tag().seq, first.seq);
}

#[test]
fn genuine_growth_still_translates() {
    let mut h = Harness::with_config(instant_config());
    h.frame(0);
    h.text("I don't know");
    h.tick(0);
    let first = h.last_tag();

    h.text("I don't know why");
    h.tick(0);
    assert_eq!(h.tags.len(), 2);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 1);
    assert_eq!(h.pipeline.diagnostics().phrase_variants_suppressed, 0);
    let second = h.last_tag();
    assert_eq!(second.seq, first.seq);
    assert!(second.revision > first.revision);
}

#[test]
fn interior_change_starts_a_new_line() {
    let mut h = Harness::with_config(instant_config());
    h.frame(0);
    h.text("Open the door.");
    h.tick(0);
    let first = h.last_tag();

    h.text("Close the window.");
    h.tick(0);
    assert_eq!(h.tags.len(), 2);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 2);
    assert_eq!(h.pipeline.diagnostics().phrase_variants_suppressed, 0);
    assert_ne!(h.last_tag().seq, first.seq);
}

#[test]
fn short_core_with_affix_is_not_phrase_identity() {
    let mut h = Harness::with_config(instant_config());
    h.frame(0);
    h.text("Hi!");
    h.tick(0);
    let first = h.last_tag();

    h.text("GIN Hi!");
    h.tick(0);
    assert_eq!(h.pipeline.diagnostics().phrase_variants_suppressed, 0);
    assert_eq!(
        h.tags.len(),
        2,
        "a short core must still be translated again"
    );
    let second = h.last_tag();
    assert_eq!(second.seq, first.seq);
    assert!(second.revision > first.revision);
}

#[test]
fn a_translation_that_echoes_context_is_not_shown_as_the_new_line() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("I'm glad you showed up.I want you to do something for me..");
    h.tick(500);
    let first = h.last_tag();
    let old_translation = "Рад, что ты пришёл. Хочу, чтобы ты сделал кое-что для меня.";
    h.translation_ok(first, old_translation);

    h.frame(10);
    h.text("What do you want?");
    h.tick(500);
    let second = h.last_tag();

    let actions = h.translation_delta(second, "Рад, что");
    if let Some(panel) = h.panel(&actions) {
        assert_ne!(
            panel.current().map(|entry| entry.text()),
            Some("Рад, что"),
            "a context echo must not be shown as the new line"
        );
    }

    let actions = h.translation_ok(second, old_translation);
    let panel = h.panel(&actions).expect("panel after the echoed result");
    assert!(
        panel.entries().iter().all(|entry| entry.text() != "⚠"),
        "an echoed line must be dropped instead of showing a warning marker"
    );
    assert_eq!(
        panel.len(),
        1,
        "only the already-displayed line should remain"
    );
    assert_eq!(h.pipeline.diagnostics().context_echo_dropped, 1);
}

#[test]
fn a_context_echo_prefix_is_stripped_from_a_valid_translation() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("I'm glad you showed up.I want you to do something for me..");
    h.tick(500);
    let first = h.last_tag();
    let old_translation = "Рад, что ты пришёл. Хочу, чтобы ты сделал кое-что для меня.";
    h.translation_ok(first, old_translation);

    h.frame(10);
    h.text("What do you want?");
    h.tick(500);
    let second = h.last_tag();
    let actions = h.translation_ok(second, &format!("{old_translation}\nWhat do you want?"));
    let panel = h.panel(&actions).expect("panel after the echoed result");
    assert_eq!(
        panel.current().map(|entry| entry.text()),
        Some("What do you want?"),
        "only the current line translation should remain"
    );
}

#[test]
fn duplicate_text_reuses_the_last_translation_without_a_request() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_ok(tag, "Привет");
    assert_eq!(h.pipeline.state(), PipelineState::Showing);

    h.frame(40);
    let actions = h.text("こんにちは世界です");
    assert_eq!(translate_actions(&actions), 0);
    assert_eq!(h.pipeline.state(), PipelineState::Showing);

    // OCR jitter on a long line: still no request.
    h.frame(41);
    let actions = h.text("こんにちは世界でず");
    assert_eq!(translate_actions(&actions), 0);
    assert_eq!(h.pipeline.state(), PipelineState::Showing);

    // Genuine change: settle then request.
    h.frame(42);
    h.text("さようなら世界です");
    assert_eq!(h.pipeline.state(), PipelineState::Settling);
    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 1);
}

#[test]
fn transient_text_before_no_text_is_discarded() {
    let mut h = Harness::new();
    h.frame(0);
    let actions = h.text("ゴミのようなテキスト");
    assert_eq!(h.pipeline.state(), PipelineState::Settling);
    assert_eq!(translate_actions(&actions), 0);

    let actions = h.ocr(Ok(OcrOutcome::NoText));
    assert_eq!(translate_actions(&actions), 0);
    assert_eq!(h.pipeline.state(), PipelineState::Watching);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 0);
    assert_eq!(h.pipeline.diagnostics().transient_lines_dropped, 1);
    assert_eq!(
        h.pipeline.diagnostics().last_skip_reason,
        Some("provisional")
    );

    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 0);
}

#[test]
fn short_text_below_the_minimum_is_ignored_before_line_creation() {
    let mut h = Harness::with_config(PipelineConfig {
        min_text_chars: 15,
        ..config()
    });
    h.frame(0);
    let actions = h.text("こんにちは");

    assert_eq!(translate_actions(&actions), 0);
    assert!(h.panel(&actions).is_none());
    assert_eq!(h.pipeline.diagnostics().short_text_ignored, 1);
    assert_eq!(h.pipeline.diagnostics().last_skip_reason, Some("short"));
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 0);
    assert_eq!(h.pipeline.state(), PipelineState::Watching);
}

#[test]
fn typewriter_growth_creates_a_line_only_after_reaching_the_minimum() {
    let mut h = Harness::with_config(PipelineConfig {
        min_text_chars: 15,
        ..config()
    });
    h.frame(0);
    h.text("こんにちは世界です");
    assert_eq!(translate_actions(&h.tick(500)), 0);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 0);

    let actions = h.text("こんにちは世界です元気ですかね");
    let actions = [actions, h.tick(500)].concat();
    assert_eq!(translate_actions(&actions), 1);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 1);
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["こんにちは世界です元気ですかね".to_owned()])
    );
}

#[test]
fn a_short_fragment_does_not_replace_an_existing_visible_line() {
    let mut h = Harness::with_config(PipelineConfig {
        min_text_chars: 15,
        ..config()
    });
    h.frame(0);
    h.text("こんにちは世界です元気ですかね");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_ok(tag, "Привет, как дела?");

    let actions = h.text("こんにちは");
    assert_eq!(translate_actions(&actions), 0);
    assert_eq!(h.pipeline.diagnostics().short_text_ignored, 1);
    assert_eq!(h.pipeline.state(), PipelineState::Showing);
    assert!(!has_hide(&h.tick(1)));
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 1);
}

#[test]
fn short_noise_starts_history_linger() {
    let mut h = Harness::with_config(PipelineConfig {
        min_text_chars: 15,
        ..config()
    });
    h.frame(0);
    h.text("こんにちは世界です元気ですかね");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_ok(tag, "Привет, как дела?");

    h.text("はい");
    assert!(!has_hide(&h.tick(2499)));
    assert!(has_hide(&h.tick(1)));
}

#[test]
fn zero_minimum_text_disables_the_filter() {
    let mut h = Harness::with_config(PipelineConfig {
        min_text_chars: 0,
        ..config()
    });
    h.frame(0);
    let actions = h.text("はい");
    let actions = [actions, h.tick(500)].concat();
    assert_eq!(translate_actions(&actions), 1);
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["はい".to_owned()])
    );
    assert_eq!(h.pipeline.diagnostics().short_text_ignored, 0);
}

#[test]
fn replaced_text_before_confirmation_is_discarded() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("最初のテキスト");
    let actions = h.text("次のテキスト");
    assert_eq!(translate_actions(&actions), 0);

    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 1);
    let request = actions
        .iter()
        .find_map(|action| match action {
            PipelineAction::Translate { request, .. } => Some(request),
            _ => None,
        })
        .expect("translation request for the surviving text");
    assert_eq!(request.source_text(), "次のテキスト");
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 1);
    assert_eq!(h.pipeline.diagnostics().transient_lines_dropped, 1);
}

#[test]
fn confirmed_line_grows_then_no_text_is_not_dropped() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界");
    h.tick(500);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 1);

    h.text("こんにちは世界です");
    let actions = h.ocr(Ok(OcrOutcome::NoText));
    assert_eq!(h.pipeline.diagnostics().transient_lines_dropped, 0);
    assert_ne!(h.pipeline.state(), PipelineState::Watching);
    assert!(!has_hide(&actions));
}

#[test]
fn typewriter_growth_before_confirmation_keeps_one_line() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは");
    h.tick(300);
    h.text("こんにちは世界");
    assert_eq!(translate_actions(&h.tick(499)), 0);

    let actions = h.tick(501);
    assert_eq!(translate_actions(&actions), 1);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 1);
    let tag = h.last_tag();
    assert_eq!(tag.seq, 1);
    let panel = h.panel(&actions).expect("pending panel");
    assert_eq!(panel_texts(panel), ["こんにちは世界"]);
}

#[test]
fn flicker_between_two_lines_is_suppressed() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Привет");

    let actions = h.text("さようなら世界です");
    assert_eq!(translate_actions(&actions), 0);
    let actions = h.text("こんにちは世界です");
    assert_eq!(translate_actions(&actions), 0);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 1);
    assert_eq!(h.pipeline.diagnostics().duplicate_lines_suppressed, 1);
    assert_eq!(h.pipeline.diagnostics().transient_lines_dropped, 1);
    assert_eq!(h.pipeline.diagnostics().last_skip_reason, Some("duplicate"));
    assert_eq!(h.pipeline.state(), PipelineState::Showing);

    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 0);
}

#[test]
fn a_truncated_ocr_variant_is_jitter_not_a_new_line() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Это длинная строка");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_ok(tag, "Это длинная строка");

    let actions = h.text("Это длинная");
    assert_eq!(translate_actions(&actions), 0);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 1);
    assert_eq!(h.pipeline.diagnostics().truncated_variants_suppressed, 1);
    assert_eq!(h.pipeline.diagnostics().last_skip_reason, Some("truncated"));
    assert_eq!(h.pipeline.state(), PipelineState::Showing);

    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 0);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 1);
}

#[test]
fn repeated_truncated_variants_do_not_allocate_another_slot() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Это длинная строка");
    h.tick(500);
    let tag = h.last_tag();
    let actions = h.translation_ok(tag, "Это длинная строка");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Это длинная строка".to_owned()])
    );

    h.text("Это длинная");
    let actions = h.text("Это длинная стр");
    assert_eq!(translate_actions(&actions), 0);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 1);
    assert_eq!(h.pipeline.diagnostics().truncated_variants_suppressed, 2);
    assert_eq!(h.pipeline.state(), PipelineState::Showing);
    let actions = h.tick(1);
    assert!(h.panel(&actions).is_none());
}

#[test]
fn a_different_shorter_line_is_still_a_new_subtitle() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Это длинная строка");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_ok(tag, "Это длинная строка");

    h.text("Другая строка");
    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 1);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 2);
    assert_eq!(h.pipeline.diagnostics().truncated_variants_suppressed, 0);
}

#[test]
fn different_sources_with_the_same_translation_are_both_added() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Первая длинная строка");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Yes.");

    h.text("Вторая длинная строка");
    h.tick(500);
    let second = h.last_tag();
    let actions = h.translation_ok(second, "Yes.");
    let panel = h.panel(&actions).expect("panel");
    assert_eq!(
        panel_texts(panel),
        ["Yes.", "Yes."],
        "a distinct source line keeps its own row even with an identical translation"
    );
    assert_eq!(
        panel.current().map(|entry| entry.kind()),
        Some(overglot_core::PanelEntryKind::Current)
    );
}

#[test]
fn an_identical_translation_keeps_the_two_row_panel_height() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Первая длинная строка");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Одинаковый перевод");

    h.text("Вторая длинная строка");
    h.tick(500);
    let second = h.last_tag();
    let actions = h.translation_ok(second, "Одинаковый перевод");
    let panel = h.panel(&actions).expect("panel");

    let style = OverlayStyle {
        history_slots: 2,
        slot_lines: 2,
        ..OverlayStyle::default()
    };
    let rendered = render_panel(panel, &style, 1920).unwrap();
    let one = PanelLayout::with_slot_lines(&style, 1920, &[1]).unwrap();
    let two = PanelLayout::with_slot_lines(&style, 1920, &[1, 1]).unwrap();
    assert_ne!(rendered.height, one.height);
    assert_eq!(rendered.height, two.height);
}

#[test]
fn different_adjacent_translations_are_both_preserved() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Первая длинная строка");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Первый перевод");

    h.text("Вторая длинная строка");
    h.tick(500);
    let second = h.last_tag();
    let actions = h.translation_ok(second, "Второй перевод");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec![
            "Первый перевод".to_owned(),
            "Второй перевод".to_owned()
        ])
    );
}

#[test]
fn a_provider_repeat_keeps_its_own_row_and_the_pending_row() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Первая длинная строка");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Одинаковый перевод");

    h.frame(10);
    h.text("Вторая длинная строка");
    h.tick(500);

    h.frame(11);
    h.text("Третья длинная строка");
    let actions = h.tick(500);
    let third = h.last_tag();
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec![
            "Одинаковый перевод".to_owned(),
            "Вторая длинная строка".to_owned(),
            "Третья длинная строка".to_owned()
        ]),
        "the repeat occupies a placeholder before its translation arrives"
    );

    let actions = h.translation_ok(third, "Одинаковый перевод");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec![
            "Одинаковый перевод".to_owned(),
            "Вторая длинная строка".to_owned(),
            "Одинаковый перевод".to_owned()
        ]),
        "the distinct third line keeps its row; the unrelated pending row stays"
    );
    assert_eq!(h.pipeline.diagnostics().lines_displayed, 3);
}

#[test]
fn a_multi_line_repeat_block_is_internally_deduplicated() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Первая длинная строка");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Одинаковый перевод");

    h.frame(10);
    h.text("Вторая длинная строка");
    h.tick(500);
    let second = h.last_tag();

    let actions = h.translation_ok(second, "Одинаковый перевод\nОдинаковый перевод");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec![
            "Одинаковый перевод".to_owned(),
            "Одинаковый перевод".to_owned()
        ]),
        "the block is one row after internal dedup, beside the earlier source's row"
    );
}

#[test]
fn an_internal_duplicate_in_the_first_translation_is_collapsed() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Первая длинная строка");
    h.tick(500);
    let tag = h.last_tag();

    let actions = h.translation_ok(tag, "Одинаковый перевод\nОдинаковый перевод");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Одинаковый перевод".to_owned()]),
        "adjacent identical translation lines must render once"
    );
}

#[test]
fn a_spacing_variant_of_another_translation_is_preserved() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Первая длинная строка");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(
        first,
        "-Нет, нет... Видишь, у меня такого добра слишком много...",
    );

    h.frame(10);
    h.text("Вторая длинная строка");
    h.tick(500);
    let second = h.last_tag();

    let actions = h.translation_ok(
        second,
        "- Нет, нет... Видишь, у меня такого добра слишком много...",
    );
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec![
            "-Нет, нет... Видишь, у меня такого добра слишком много...".to_owned(),
            "- Нет, нет... Видишь, у меня такого добра слишком много...".to_owned()
        ]),
        "whitespace differences do not merge distinct source lines"
    );
}

#[test]
fn a_mixed_repeated_and_new_block_keeps_all_lines() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Первая длинная строка");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Одинаковый перевод");

    h.frame(10);
    h.text("Вторая длинная строка");
    h.tick(500);
    let second = h.last_tag();

    let actions = h.translation_ok(
        second,
        "Одинаковый перевод\nОдинаковый перевод\nНовая строка",
    );
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec![
            "Одинаковый перевод".to_owned(),
            "Одинаковый перевод\nНовая строка".to_owned()
        ])
    );
}

#[test]
fn a_distinct_multi_line_translation_is_preserved() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Первая длинная строка");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Первый перевод");

    h.frame(10);
    h.text("Вторая длинная строка");
    h.tick(500);
    let second = h.last_tag();

    let actions = h.translation_ok(second, "Второй перевод\nТретий перевод");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec![
            "Первый перевод".to_owned(),
            "Второй перевод\nТретий перевод".to_owned()
        ])
    );
}

#[test]
fn a_cached_repeat_of_a_previous_translation_gets_its_own_row() {
    let mut h = Harness::with_config(PipelineConfig {
        context_lines: 0,
        ..config()
    });
    h.frame(0);
    h.text("Первая длинная строка");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Одинаковый перевод");

    h.frame(10);
    h.text("Вторая длинная строка");
    let actions = h.tick(500);
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec![
            "Одинаковый перевод".to_owned(),
            "Вторая длинная строка".to_owned()
        ])
    );

    h.frame(11);
    h.text("Первая длинная строка");
    let actions = h.tick(500);
    assert_eq!(
        translate_actions(&actions),
        0,
        "the repeat is served from the cache"
    );
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec![
            "Одинаковый перевод".to_owned(),
            "Вторая длинная строка".to_owned(),
            "Одинаковый перевод".to_owned()
        ]),
        "the cached repeat gets its own row"
    );
    assert_eq!(h.pipeline.diagnostics().lines_displayed, 3);
}

#[test]
fn a_long_current_translation_grows_the_rendered_panel() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Короткая строка");
    h.tick(500);
    let first = h.last_tag();
    let translation = "Это очень длинный перевод текущей реплики, который должен занять несколько строк и не обрезаться многоточием в текущем слоте панели, даже если предыдущие реплики остаются ограниченными.";
    let actions = h.translation_ok(first, translation);
    let panel = h.panel(&actions).expect("panel");

    let style = OverlayStyle {
        history_slots: 2,
        slot_lines: 2,
        ..OverlayStyle::default()
    };
    let rendered = render_panel(panel, &style, 1920).unwrap();
    let capped = PanelLayout::with_slot_lines(&style, 1920, &[style.slot_lines as usize]).unwrap();
    assert!(rendered.lines > style.slot_lines);
    assert!(rendered.height > capped.height);
}

#[test]
fn a_pending_source_block_with_repeated_lines_renders_one_copy() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Одинаковая строка\nОдинаковая строка");

    let actions = h.tick(500);
    let panel = h.panel(&actions).expect("pending panel");
    assert_eq!(
        panel_texts(panel),
        ["Одинаковая строка"],
        "the pending source placeholder must not repeat the same physical line"
    );

    let style = OverlayStyle {
        history_slots: 2,
        slot_lines: 2,
        ..OverlayStyle::default()
    };
    let rendered = render_panel(panel, &style, 1920).unwrap();
    let one = PanelLayout::with_slot_lines(&style, 1920, &[1]).unwrap();
    assert_eq!(
        rendered.height, one.height,
        "the collapsed placeholder must occupy one rendered line"
    );
}

#[test]
fn a_pending_row_between_equal_translations_keeps_all_rows() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Первая длинная строка");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Одинаковый перевод");

    h.text("Вторая длинная строка");
    h.tick(500);

    h.text("Третья длинная строка");
    h.tick(500);
    let third = h.last_tag();
    let actions = h.translation_ok(third, "Одинаковый перевод");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec![
            "Одинаковый перевод".to_owned(),
            "Вторая длинная строка".to_owned(),
            "Одинаковый перевод".to_owned()
        ]),
        "the third translation keeps its row and the middle pending row stays"
    );
}

#[test]
fn identical_dots_placeholders_keep_their_reserved_slots() {
    let mut h = Harness::with_config(PipelineConfig {
        placeholder: PlaceholderMode::Dots,
        ..config()
    });
    h.frame(0);
    h.text("Первая длинная строка");
    h.tick(500);
    let actions = h.text("Вторая длинная строка");
    let actions = [actions, h.tick(500)].concat();
    let panel = h.panel(&actions).expect("panel");
    assert_eq!(panel.entries().len(), 2);
    assert!(panel.entries().iter().all(|entry| entry.is_placeholder()));
}

#[test]
fn a_streamed_partial_internal_duplicate_is_collapsed() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Первая длинная строка");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Первый перевод");

    h.frame(10);
    h.text("Вторая длинная строка");
    h.tick(500);
    let second = h.last_tag();

    let actions = h.translation_delta(second, "Одинаковый\nОдинаковый");
    let panel = h
        .panel(&actions)
        .expect("panel after the duplicate partial lines");
    assert_eq!(
        panel_texts(panel),
        ["Первый перевод", "Одинаковый"],
        "adjacent identical partial lines render once"
    );
    assert!(panel.current().is_some_and(|entry| !entry.is_placeholder()));
}

#[test]
fn a_streamed_partial_repeat_is_shown_in_its_own_row() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Первая длинная строка");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Одинаковый перевод");

    h.frame(10);
    h.text("Вторая длинная строка");
    h.tick(500);
    let second = h.last_tag();

    let actions = h.translation_delta(second, "Одинаковый перевод");
    let panel = h.panel(&actions).expect("panel after the repeated partial");
    assert_eq!(
        panel_texts(panel),
        ["Одинаковый перевод", "Одинаковый перевод"],
        "the partial is not withheld because another source translated the same"
    );
    assert!(panel.current().is_some_and(|entry| !entry.is_placeholder()));

    let actions = h.translation_ok(second, "Одинаковый перевод");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec![
            "Одинаковый перевод".to_owned(),
            "Одинаковый перевод".to_owned()
        ]),
        "the finished translation keeps its own row"
    );
}

#[test]
fn a_finished_translation_is_shown_when_no_translated_row_is_visible() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();

    let actions = h.translation_ok(tag, "Привет");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Привет".to_owned()])
    );
}

#[test]
fn repeat_after_a_confirmed_line_is_a_new_occurrence() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Привет");

    h.text("さようなら世界です");
    h.tick(500);
    let second = h.last_tag();
    h.translation_ok(second, "Пока");

    let actions = h.text("こんにちは世界です");
    assert_eq!(translate_actions(&actions), 0);
    let actions = h.tick(500);
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec![
            "Привет".to_owned(),
            "Пока".to_owned(),
            "Привет".to_owned()
        ])
    );
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 3);
    assert_eq!(h.pipeline.diagnostics().duplicate_lines_suppressed, 0);
    assert_eq!(h.pipeline.diagnostics().transient_lines_dropped, 0);
}

#[test]
fn a_short_but_different_line_is_a_new_subtitle() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("はい");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Да");

    h.frame(50);
    h.text("いいえ");
    assert_eq!(h.pipeline.state(), PipelineState::Settling);
    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 1);
    let second = h.last_tag();
    assert_ne!(second.seq, first.seq);
}

#[test]
fn translation_failure_shows_in_the_slot_and_later_lines_recover() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    let actions = h.translation_failed(tag, TranslationError::Timeout);
    let panel = h.panel(&actions).expect("failed slot panel");
    assert_eq!(panel_texts(panel), ["⚠"]);
    assert!(actions.iter().any(|a| matches!(
        a,
        PipelineAction::Status(StatusEvent::Error {
            stage: Stage::Translation,
            ..
        })
    )));

    h.text("さようなら世界です");
    h.tick(500);
    let tag = h.last_tag();
    let actions = h.translation_ok(tag, "До свидания");
    let panel = h.panel(&actions).expect("panel");
    assert_eq!(panel_texts(panel), ["⚠", "До свидания"]);
}

#[test]
fn pause_resets_the_dialogue_and_resume_starts_watching() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_ok(tag, "Привет");
    h.handle(PipelineEvent::Pause { now_ms: h.now });
    assert_eq!(h.pipeline.state(), PipelineState::Paused);

    h.handle(PipelineEvent::Resume { now_ms: h.now });
    assert_eq!(h.pipeline.state(), PipelineState::Watching);
    h.frame(1);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 0, "the cache survives a pause");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Привет".to_owned()])
    );
}

#[test]
fn translation_failure_is_reported_and_a_later_line_recovers() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    let actions = h.translation_failed(tag, TranslationError::Timeout);
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, PipelineAction::Status(StatusEvent::Showing { .. })))
    );

    h.frame(70);
    h.text("さようなら世界です");
    h.tick(500);
    let tag = h.last_tag();
    let actions = h.translation_ok(tag, "До свидания");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["⚠".to_owned(), "До свидания".to_owned()])
    );
}

#[test]
fn diagnostics_record_skip_reasons_and_stage_timings() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    // A second identical frame is skipped.
    h.frame(0);
    // Paused frames are skipped too.
    h.handle(PipelineEvent::Pause { now_ms: h.now });
    h.frame(99);
    let diagnostics = h.pipeline.diagnostics();
    assert!(diagnostics.frames_skipped_unchanged >= 1);
    assert!(diagnostics.frames_skipped_paused >= 1);
    assert_eq!(diagnostics.last_ocr_ms, Some(120));
    assert_eq!(diagnostics.ocr_runs, 1);
}

#[test]
fn region_change_resets_the_gate_and_hides() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_ok(tag, "Привет");
    assert_eq!(h.pipeline.state(), PipelineState::Showing);

    let actions = h.handle(PipelineEvent::RegionChanged {
        now_ms: h.now,
        region: Region::default(),
    });
    assert!(has_hide(&actions));
    assert_eq!(h.pipeline.state(), PipelineState::Watching);

    let actions = h.frame(0);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
}

#[test]
fn idle_mode_locks_after_similar_passes_and_keeps_the_panel() {
    let mut h = Harness::with_config(idle_config());
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(600);
    h.frame(30);
    h.text("こんにちは世界です");
    h.tick(600);
    h.frame(60);
    h.text("こんにちは世界です");
    let diagnostics = h.pipeline.diagnostics();
    assert_eq!(diagnostics.idle_lock_enters, 1);
    assert!(diagnostics.idle_lock_active);

    // While locked, changed frames skip OCR and the panel keeps its state.
    let actions = h.frame(90);
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
    assert!(!has_hide(&actions));
    assert_eq!(h.pipeline.diagnostics().last_skip_reason, Some("idle-lock"));
    assert!(h.pipeline.diagnostics().frames_skipped_idle >= 1);
}

#[test]
fn idle_mode_disabled_keeps_running_ocr() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    // A changed frame dispatches immediately.
    h.frame(30);
    h.frame(30);
    h.text("こんにちは世界です");
    h.frame(60);
    h.frame(60);
    h.text("こんにちは世界です");
    let diagnostics = h.pipeline.diagnostics();
    assert_eq!(diagnostics.idle_lock_enters, 0);
    assert!(!diagnostics.idle_lock_active);
    assert_eq!(diagnostics.frames_skipped_idle, 0);
    assert_eq!(diagnostics.ocr_runs, 3);
}

#[test]
fn changed_frame_dispatches_without_waiting_for_a_quiet_frame() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    let actions = h.frame(30);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
    assert_eq!(h.pipeline.diagnostics().ocr_runs, 2);
}

#[test]
fn ocr_completion_does_not_start_a_back_to_back_pass() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    let actions = h.frame(30);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
    // A changed frame while OCR is busy only latches a dispatch, it does not
    // queue the old pixels.
    let actions = h.frame(60);
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
    let actions = h.text("こんにちは世界です");
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
    // The next captured frame supplies fresh pixels.
    let actions = h.frame(60);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
}

#[test]
fn a_text_result_clears_the_no_text_backoff() {
    let mut h = Harness::new();
    h.frame(0);
    h.ocr(Ok(OcrOutcome::NoText));
    h.tick(1_100);
    let actions = h.frame(30);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
    h.text("こんにちは世界です");
    let actions = h.frame(60);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
    assert_eq!(h.pipeline.diagnostics().ocr_runs, 3);
}

#[test]
fn a_newer_change_dispatches_after_the_in_flight_pass() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    let actions = h.frame(30);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
    h.frame(60);
    h.text("こんにちは世界です");
    let actions = h.frame(60);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
    assert_eq!(h.pipeline.diagnostics().ocr_runs, 3);
}

#[test]
fn no_text_backoff_limits_changed_frame_probes_to_one_per_second() {
    let mut h = Harness::new();
    h.frame(0);
    h.ocr(Ok(OcrOutcome::NoText));
    // Inside the backoff a changed frame dispatches nothing.
    let actions = h.frame(30);
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
    h.tick(1_100);
    let actions = h.frame(60);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
    assert_eq!(h.pipeline.diagnostics().ocr_runs, 2);
}

#[test]
fn no_text_retry_dispatches_a_new_line_in_the_same_band() {
    let mut h = Harness::new();
    h.frame_rgba(band_frame(0));
    h.ocr(Ok(band_text_outcome("こんにちは世界です")));
    h.frame_rgba(band_frame(30));
    h.ocr(Ok(OcrOutcome::NoText));
    // The retained band lets one new line bypass the remaining backoff.
    h.tick(100);
    let actions = h.frame_rgba(band_frame(60));
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
    // The retry is one-shot: the band is cleared, so a further no-text result
    // restores the normal backoff.
    h.ocr(Ok(OcrOutcome::NoText));
    h.tick(100);
    let actions = h.frame_rgba(band_frame(90));
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
}

#[test]
fn idle_lock_releases_on_real_change_after_min_idle() {
    let mut h = Harness::with_config(idle_config());
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(600);
    h.frame(30);
    h.text("こんにちは世界です");
    h.tick(600);
    h.frame(60);
    h.text("こんにちは世界です");
    // A real change before the minimum idle time skips OCR.
    h.tick(100);
    let actions = h.frame(90);
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
    assert!(h.pipeline.diagnostics().idle_lock_active);

    // Once the minimum idle time has passed, a quiet band releases the latch
    // and the current frame is forced through OCR.
    h.tick(2100);
    let actions = h.frame(90);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
    let diagnostics = h.pipeline.diagnostics();
    assert_eq!(diagnostics.idle_lock_exits, 1);
    assert!(diagnostics.idle_time_ms >= 250);
    assert!(!diagnostics.idle_lock_active);
}

#[test]
fn idle_lock_releases_after_the_changing_band_settles() {
    let mut h = Harness::with_config(idle_config());
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(600);
    h.frame(30);
    h.text("こんにちは世界です");
    h.tick(600);
    h.frame(60);
    h.text("こんにちは世界です");
    // Past the minimum idle time, the changing frame latches the release. A
    // probe may also run if the idle interval elapsed; the lock itself stays
    // until the band is quiet again.
    h.tick(2100);
    let actions = h.frame(90);
    if actions
        .iter()
        .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    {
        h.text("こんにちは世界です");
    }
    assert!(h.pipeline.diagnostics().idle_lock_active);
    let actions = h.frame(90);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
    let diagnostics = h.pipeline.diagnostics();
    assert_eq!(diagnostics.idle_lock_exits, 1);
    assert!(!diagnostics.idle_lock_active);
}

#[test]
fn manual_pause_overrides_the_idle_lock() {
    let mut h = Harness::with_config(idle_config());
    h.frame(0);
    h.text("こんにちは世界です");
    h.frame(30);
    h.text("こんにちは世界です");
    h.frame(60);
    h.text("こんにちは世界です");
    assert!(h.pipeline.diagnostics().idle_lock_active);

    let actions = h.handle(PipelineEvent::Pause { now_ms: h.now });
    assert!(has_hide(&actions), "pausing hides the overlay");
    assert!(!h.pipeline.diagnostics().idle_lock_active);

    h.handle(PipelineEvent::Resume { now_ms: h.now });
    // The lock and pass streak were cleared, so the next frame runs OCR.
    let actions = h.frame(90);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
}

#[test]
fn region_change_clears_the_idle_lock() {
    let mut h = Harness::with_config(idle_config());
    h.frame(0);
    h.text("こんにちは世界です");
    h.frame(30);
    h.text("こんにちは世界です");
    h.frame(60);
    h.text("こんにちは世界です");
    assert!(h.pipeline.diagnostics().idle_lock_active);

    h.handle(PipelineEvent::RegionChanged {
        now_ms: h.now,
        region: Region::default(),
    });
    assert!(!h.pipeline.diagnostics().idle_lock_active);
    let actions = h.frame(0);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
}

#[test]
fn settings_change_applies_the_idle_mode_toggle() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.frame(30);
    h.text("こんにちは世界です");
    // Enabling the idle mode through a settings change starts a fresh pass
    // streak.
    h.settings(idle_config());
    h.frame(60);
    h.text("こんにちは世界です");
    h.frame(90);
    h.text("こんにちは世界です");
    h.frame(120);
    h.text("こんにちは世界です");
    assert_eq!(h.pipeline.diagnostics().idle_lock_enters, 1);
    let actions = h.frame(150);
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
}

#[test]
fn adaptive_cadence_stretches_and_bursts_after_stillness() {
    let mut h = Harness::with_config(idle_config());
    h.frame(0);
    h.ocr(Ok(OcrOutcome::NoText));
    // Identical frames are quiet samples: the ladder stretches and the gate
    // skips OCR while capture keeps running.
    for _ in 0..4 {
        h.frame(0);
    }
    assert_eq!(h.pipeline.ocr_probe_interval_ms(), 1500);
    for _ in 0..8 {
        h.frame(0);
    }
    assert_eq!(h.pipeline.ocr_probe_interval_ms(), 6000);
    let diagnostics = h.pipeline.diagnostics();
    assert_eq!(diagnostics.ocr_runs, 1, "still frames do not rerun OCR");

    // A real change after deep stillness starts a fast-detection burst once
    // the no-text probe backoff has elapsed, and dispatches immediately.
    h.tick(1100);
    let actions = h.frame(30);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::RunOcr { .. }))
    );
    let diagnostics = h.pipeline.diagnostics();
    assert_eq!(diagnostics.fast_bursts, 1);
    assert_eq!(h.pipeline.ocr_probe_interval_ms(), 250);
    assert!(diagnostics.cadence_transitions >= 3);
}

#[test]
fn shutdown_cancels_and_destroys_the_overlay() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let actions = h.handle(PipelineEvent::Shutdown { now_ms: h.now });
    assert!(has_cancel_all(&actions));
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, PipelineAction::DestroyOverlay))
    );
    assert_eq!(h.pipeline.state(), PipelineState::Idle);
}

#[test]
fn diagnostics_defaults_are_empty() {
    let diagnostics = Diagnostics::default();
    assert_eq!(diagnostics.frames_seen, 0);
    assert_eq!(diagnostics.translation_errors, 0);
    assert_eq!(diagnostics.display_drops, 0);
    assert_eq!(diagnostics.lines_displayed, 0);
    assert_eq!(diagnostics.transient_lines_dropped, 0);
    assert_eq!(diagnostics.duplicate_lines_suppressed, 0);
    assert_eq!(diagnostics.short_text_ignored, 0);
    assert_eq!(diagnostics.truncated_variants_suppressed, 0);
    assert_eq!(diagnostics.phrase_variants_suppressed, 0);
    assert_eq!(diagnostics.frames_skipped_idle, 0);
    assert_eq!(diagnostics.idle_lock_enters, 0);
    assert_eq!(diagnostics.idle_lock_exits, 0);
    assert_eq!(diagnostics.idle_time_ms, 0);
    assert!(!diagnostics.idle_lock_active);
    assert_eq!(diagnostics.cadence_transitions, 0);
    assert_eq!(diagnostics.fast_bursts, 0);
    assert_eq!(diagnostics.last_skip_reason, None);
}

#[test]
fn a_repeated_line_is_served_from_disk_after_reopening_the_pipeline() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("translations.redb");
    let cache_config = PersistentCacheConfig {
        hot_capacity: 1,
        max_entries: 100,
    };

    {
        let mut h = Harness::with_cache(config(), TranslationCache::open(&path, cache_config));
        h.frame(0);
        h.text("こんにちは世界です");
        h.tick(500);
        let tag = h.last_tag();
        h.translation_ok(tag, "Привет");
        assert_eq!(h.pipeline.diagnostics().disk_cache_hits, 0);
    }

    let mut h = Harness::with_cache(config(), TranslationCache::open(&path, cache_config));
    h.frame(10);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 0);
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Привет".to_owned()])
    );
    assert_eq!(h.pipeline.diagnostics().disk_cache_hits, 1);
}

#[test]
fn a_fallback_served_line_is_served_from_disk_without_the_primary() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("translations.redb");
    let cache_config = PersistentCacheConfig {
        hot_capacity: 1,
        max_entries: 100,
    };
    let mut config = config();
    config
        .engines
        .push(overglot_app::pipeline::state::EngineSlot {
            kind: EngineKind::Deepl,
            identity: "deepl".into(),
            model: String::new(),
        });

    {
        let mut h =
            Harness::with_cache(config.clone(), TranslationCache::open(&path, cache_config));
        h.frame(0);
        h.text("こんにちは世界です");
        h.tick(500);
        let tag = h.last_tag();
        h.translation_result_meta(
            tag,
            Ok("Привет".into()),
            Some(EngineKind::Deepl),
            1,
            vec![overglot_app::translation_service::EngineFailure {
                engine: EngineKind::OpenAi,
                reason: "HTTP 500".into(),
            }],
        );
    }

    let mut h = Harness::with_cache(config, TranslationCache::open(&path, cache_config));
    h.frame(10);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    assert_eq!(
        translate_actions(&actions),
        0,
        "the fallback entry is reused without a new chain request"
    );
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Привет".to_owned()])
    );
    assert_eq!(h.pipeline.diagnostics().disk_cache_hits, 1);
}

#[test]
fn a_legacy_cached_translation_with_html_entities_is_decoded() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("translations.redb");
    let cache_config = PersistentCacheConfig {
        hot_capacity: 4,
        max_entries: 100,
    };

    let key = {
        let mut h = Harness::with_cache(config(), TranslationCache::open(&path, cache_config));
        h.frame(0);
        h.text("こんにちは世界です");
        first_cache_key(&h.tick(500))
    };
    let mut cache = TranslationCache::open(&path, cache_config);
    cache.store(key, "Том &gt; Джерри &amp; друзья".to_owned());

    let mut h = Harness::with_cache(config(), cache);
    h.frame(10);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 0, "the cache serves the line");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Том > Джерри & друзья".to_owned()])
    );
    assert_eq!(h.pipeline.diagnostics().cache_hits, 1);
}

#[test]
fn a_near_duplicate_line_is_served_fuzzily_in_a_new_session() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("translations.redb");
    let base = "今日はとても良い天気なので公園で弁当を食べることにしました";
    let near = "今日はとても良い天気なので公園で巾当を食べることにしました";
    let cache_config = PersistentCacheConfig {
        hot_capacity: 4,
        max_entries: 100,
    };

    {
        let mut h = Harness::with_cache(
            config(),
            TranslationCache::open(&path, cache_config)
                .with_fuzzy_lookup(FuzzyLookupConfig::default()),
        );
        h.frame(0);
        h.text(base);
        let actions = h.tick(500);
        assert_eq!(translate_actions(&actions), 1);
        let tag = h.last_tag();
        h.translation_ok(tag, "Привет");
    }

    let mut h = Harness::with_cache(
        config(),
        TranslationCache::open(&path, cache_config).with_fuzzy_lookup(FuzzyLookupConfig::default()),
    );
    h.frame(0);
    h.text(near);
    let actions = h.tick(500);
    assert_eq!(
        translate_actions(&actions),
        0,
        "the near-duplicate is served without a provider request"
    );
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Привет".to_owned()])
    );
    assert_eq!(h.pipeline.diagnostics().cache_hits, 1);
    assert_eq!(h.pipeline.diagnostics().fuzzy_cache_hits, 1);
    assert_eq!(h.pipeline.diagnostics().fuzzy_cache_misses, 0);
    assert!(
        h.pipeline
            .diagnostics()
            .last_fuzzy_similarity
            .unwrap_or(0.0)
            >= 0.85
    );

    // An unrelated line passes the guards but finds nothing: a counted miss
    // that goes to the provider.
    let actions = {
        h.frame(1);
        h.text("駅の馬はみな疲れてしまって進めなかったので歩いて帰りました");
        h.tick(500)
    };
    assert_eq!(translate_actions(&actions), 1);
    assert_eq!(h.pipeline.diagnostics().fuzzy_cache_misses, 1);
    assert_eq!(h.pipeline.diagnostics().fuzzy_cache_hits, 1);

    // A short line never enters the similarity layer: neither counted.
    let actions = {
        h.frame(2);
        h.text("こんにちは");
        h.tick(500)
    };
    assert_eq!(translate_actions(&actions), 1);
    assert_eq!(h.pipeline.diagnostics().fuzzy_cache_misses, 1);
    assert_eq!(h.pipeline.diagnostics().fuzzy_cache_hits, 1);
}

fn synthetic_key(index: usize) -> CacheKey {
    CacheKey {
        normalized_text: format!("synthetic {index}"),
        provider: "deepseek".into(),
        model: "deepseek-flash".into(),
        source_language: Language::Ja,
        target_language: "ru".into(),
        prompt_fingerprint: format!("synthetic-fingerprint-{index}"),
        prompt_options: "3:20".into(),
        game_notes: String::new(),
        prompt_identity: 0,
        engine: overglot_core::EngineKind::OpenAi,
    }
}

#[test]
fn an_oversized_journal_does_not_block_new_translations() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("translations.redb");
    {
        let mut seed = TranslationCache::open(
            &path,
            PersistentCacheConfig {
                hot_capacity: 1,
                max_entries: 100,
            },
        );
        for index in 0..50 {
            seed.store_at(synthetic_key(index), "перевод".into(), index as u64);
        }
        seed.flush();
    }

    let cache = TranslationCache::open(
        &path,
        PersistentCacheConfig {
            hot_capacity: 1,
            max_entries: 5,
        },
    );
    let mut h = Harness::with_cache(config(), cache);
    h.frame(0);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 1);
    assert_eq!(h.pipeline.diagnostics().disk_cache_hits, 0);
}

#[test]
fn settings_change_that_does_not_affect_the_key_preserves_the_cache() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_ok(tag, "Привет");

    let mut updated = config();
    updated.advance_mode = AdvanceMode::Manual;
    updated.min_visible_ms = 500;
    h.settings(updated);

    h.frame(2);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 0);
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Привет".to_owned()])
    );
}

#[test]
fn settings_change_updates_the_next_request() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_ok(tag, "Привет");
    assert_eq!(h.pipeline.state(), PipelineState::Showing);

    let mut updated = config();
    updated.target_language = "en".into();
    updated.game_notes = "GTA: San Andreas glossary".into();
    updated.engines[0].model = "deepseek-pro".into();
    let actions = h.settings(updated);
    assert!(has_hide(&actions));
    assert_eq!(h.pipeline.config().target_language, "en");
    assert_eq!(h.pipeline.state(), PipelineState::Watching);

    h.frame(200);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    let request = actions
        .iter()
        .find_map(|action| match action {
            PipelineAction::Translate { request, .. } => Some(request),
            _ => None,
        })
        .expect("a fresh translation request");
    assert_eq!(request.context().target_language(), "en");
    assert_eq!(request.context().game_notes(), "GTA: San Andreas glossary");
}

#[test]
fn a_style_change_creates_a_new_cache_identity_and_request() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    let neutral_key = actions
        .iter()
        .find_map(|action| match action {
            PipelineAction::Translate { keys, .. } => Some(keys[0].clone()),
            _ => None,
        })
        .expect("the neutral request carries a cache key");
    let tag = h.last_tag();
    h.translation_ok(tag, "Привет");

    let mut updated = config();
    updated.translation_style = TranslationStyle::Gangster;
    let actions = h.settings(updated);
    assert!(has_hide(&actions));
    assert_eq!(
        h.pipeline.config().translation_style,
        TranslationStyle::Gangster
    );

    h.frame(2);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    assert_eq!(
        translate_actions(&actions),
        1,
        "the neutral cache entry must not match the new style"
    );
    let gangster_key = actions
        .iter()
        .find_map(|action| match action {
            PipelineAction::Translate { keys, .. } => Some(keys[0].clone()),
            _ => None,
        })
        .expect("the styled request carries a cache key");
    assert_ne!(neutral_key, gangster_key);
}

#[test]
fn switching_back_to_a_previous_context_reuses_the_cache() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_ok(tag, "Привет");

    let mut other = config();
    other.target_language = "en".into();
    h.settings(other);
    h.frame(200);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_ok(tag, "Hello");

    h.settings(config());
    h.frame(100);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    assert_eq!(
        translate_actions(&actions),
        0,
        "the cached translation from the previous context should be reused"
    );
    let panel = h.panel(&actions).expect("cached panel");
    assert!(
        panel.entries().iter().any(|entry| entry.text() == "Привет"),
        "{panel:?}"
    );
}

#[test]
fn a_direct_and_a_pivot_bergamot_identity_do_not_share_cache_entries() {
    let mut direct = config();
    direct.engines = vec![overglot_app::pipeline::state::EngineSlot {
        kind: EngineKind::Bergamot,
        identity: String::new(),
        model: String::new(),
    }];
    direct.bergamot_packages = vec![("ja-ru".into(), vec!["direct-id".into()])];
    let mut h = Harness::with_config(direct.clone());
    h.frame(0);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 1);
    let direct_key = first_cache_key(&actions);
    let tag = h.last_tag();
    h.translation_result_meta(
        tag,
        Ok("Привет".into()),
        Some(EngineKind::Bergamot),
        0,
        Vec::new(),
    );

    let mut pivot = direct.clone();
    pivot.bergamot_packages = vec![("ja-ru".into(), vec!["jaen-id".into(), "enru-id".into()])];
    h.settings(pivot.clone());
    h.frame(1);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    assert_eq!(
        translate_actions(&actions),
        1,
        "the pivot identity must miss the direct entry"
    );
    let pivot_key = first_cache_key(&actions);
    assert_ne!(direct_key, pivot_key);
    let tag = h.last_tag();
    h.translation_result_meta(
        tag,
        Ok("Здравствуйте".into()),
        Some(EngineKind::Bergamot),
        0,
        Vec::new(),
    );

    h.settings(direct);
    h.frame(2);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    assert_eq!(
        translate_actions(&actions),
        0,
        "the direct entry is still cached after the pivot"
    );
    let panel = h.panel(&actions).expect("cached panel");
    assert!(
        panel.entries().iter().any(|entry| entry.text() == "Привет"),
        "{panel:?}"
    );
    assert!(
        !panel
            .entries()
            .iter()
            .any(|entry| entry.text() == "Здравствуйте"),
        "the pivot result must not be served for the direct identity: {panel:?}"
    );
}

#[test]
fn settings_change_applies_the_new_advance_mode() {
    let mut h = Harness::new();
    let mut updated = config();
    updated.advance_mode = AdvanceMode::Manual;
    updated.history_slots = 0;
    h.settings(updated);
    assert_eq!(h.pipeline.config().advance_mode, AdvanceMode::Manual);

    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Привет");

    h.text("さようなら世界です");
    let actions = h.tick(500);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 2);
    // Manual mode advances as soon as the previous ready line exists; no
    // timed wait is required.
    let panel = h.panel(&actions).expect("panel");
    assert_eq!(panel_texts(panel), ["さようなら世界です"]);

    let second = *h.tags.last().unwrap();
    h.translation_ok(second, "До свидания");
    assert_eq!(h.pipeline.state(), PipelineState::Showing);
}

#[test]
fn the_translation_pool_limit_is_respected() {
    let mut h = Harness::with_config(PipelineConfig {
        max_in_flight: 1,
        history_slots: 4,
        ..config()
    });
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    assert_eq!(h.pipeline.diagnostics().translation_in_flight, 1);

    h.text("さようなら世界です");
    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 0);
    assert_eq!(h.pipeline.diagnostics().translation_in_flight, 1);
    assert_eq!(h.pipeline.diagnostics().translation_queued, 1);

    let first = h.tag(1, 1);
    let actions = h.translation_ok(first, "Привет");
    assert_eq!(translate_actions(&actions), 1);
    assert_eq!(h.pipeline.diagnostics().translation_in_flight, 1);
    assert_eq!(h.pipeline.diagnostics().translation_queued, 0);
}

#[test]
fn same_line_growth_cancels_only_its_request() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let first = h.last_tag();
    assert_eq!(first.revision, 1);

    let actions = h.text("こんにちは世界ですよ");
    assert!(cancel_for(&actions, first.seq, 1));
    assert_eq!(h.pipeline.diagnostics().requests_cancelled, 1);
    assert_eq!(h.pipeline.state(), PipelineState::Settling);
}

#[test]
fn a_new_line_does_not_cancel_an_unrelated_request() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let first = h.last_tag();

    let actions = h.text("さようなら世界です");
    assert!(!cancel_for(&actions, first.seq, first.revision));
    assert!(!has_cancel_all(&actions));
    h.tick(500);

    // The old result still fills its own slot after the newer line arrived.
    let actions = h.translation_ok(first, "Привет");
    let panel = h.panel(&actions).expect("panel");
    assert_eq!(panel_texts(panel), ["Привет", "さようなら世界です"]);
}

#[test]
fn out_of_order_results_fill_reserved_slots() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let first = h.last_tag();
    h.text("さようなら世界です");
    h.tick(500);
    let second = h.last_tag();
    assert_ne!(first.seq, second.seq);
    let second_actions = h.tick(1);
    assert_eq!(translate_actions(&second_actions), 0);

    let actions = h.translation_ok(second, "До свидания");
    let panel = h.panel(&actions).expect("panel");
    assert_eq!(panel_texts(panel), ["こんにちは世界です", "До свидания"]);

    let actions = h.translation_ok(first, "Привет");
    let panel = h.panel(&actions).expect("panel");
    assert_eq!(panel_texts(panel), ["Привет", "До свидания"]);
}

#[test]
fn pending_lines_block_eviction_and_preserve_order() {
    let mut h = Harness::with_config(PipelineConfig {
        history_slots: 0,
        min_visible_ms: 1000,
        ..config()
    });
    h.frame(0);
    h.text("いちばんめ");
    h.tick(500);
    let first = h.last_tag();

    h.frame(10);
    h.text("にばんめ");
    h.tick(500);
    let second = h.last_tag();
    assert_ne!(first.seq, second.seq);

    // The first slot is still pending, so the second line waits in the queue.
    let actions = h.tick(1);
    assert!(h.panel(&actions).is_none());
    assert!(h.pipeline.diagnostics().display_queue_depth >= 1);

    let actions = h.translation_ok(first, "Первый");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Первый".to_owned()]),
        "the older pending line still blocks the queue"
    );
    let actions = h.tick(1000);
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["にばんめ".to_owned()])
    );

    let actions = h.translation_ok(second, "Второй");
    let panel = h.panel(&actions).expect("panel after drain");
    assert_eq!(panel_texts(panel), ["Второй"]);
}

#[test]
fn auto_mode_enforces_minimum_visible_time_before_eviction() {
    let mut h = Harness::with_config(PipelineConfig {
        history_slots: 0,
        min_visible_ms: 1000,
        ..config()
    });
    h.frame(0);
    h.text("いちばんめ");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Первый");

    h.frame(10);
    h.text("にばんめ");
    h.tick(500);
    let second = h.last_tag();

    let actions = h.tick(499);
    assert!(h.panel(&actions).is_none());
    let actions = h.tick(1);
    let panel = h.panel(&actions).expect("panel after the minimum time");
    assert_eq!(panel_texts(panel), ["にばんめ"]);

    h.translation_ok(second, "Второй");
}

#[test]
fn auto_mode_keeps_the_current_translation_during_the_minimum_visible_time() {
    let mut h = Harness::with_config(PipelineConfig {
        settle_ms: 0,
        history_slots: 2,
        min_visible_ms: 1000,
        ..config()
    });
    h.frame(0);
    h.text("いちばんめ");
    h.tick(0);
    let first = h.last_tag();
    let actions = h.translation_ok(first, "Первый");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Первый".to_owned()])
    );

    h.text("にばんめ");
    let actions = h.tick(0);
    if let Some(panel) = h.panel(&actions) {
        assert_eq!(
            panel_texts(panel),
            ["Первый"],
            "a new line must not demote the current translation before the minimum time"
        );
    }
    assert_eq!(h.pipeline.diagnostics().display_queue_depth, 1);

    let actions = h.tick(1000);
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Первый".to_owned(), "にばんめ".to_owned()])
    );
}

#[test]
fn auto_mode_waits_for_a_pending_translation_before_advancing() {
    let mut h = Harness::with_config(PipelineConfig {
        settle_ms: 0,
        history_slots: 2,
        min_visible_ms: 1000,
        ..config()
    });
    h.frame(0);
    h.text("いちばんめ");
    h.tick(0);
    let first = h.last_tag();

    h.text("にばんめ");
    let actions = h.tick(0);
    if let Some(panel) = h.panel(&actions) {
        assert_eq!(
            panel_texts(panel),
            ["いちばんめ"],
            "a new line must not demote a pending current line before its translation arrives"
        );
    }
    assert_eq!(h.pipeline.diagnostics().display_queue_depth, 1);

    let actions = h.translation_ok(first, "Первый");
    if let Some(panel) = h.panel(&actions) {
        assert_eq!(panel_texts(panel), ["Первый"]);
    }
    assert_eq!(h.pipeline.diagnostics().display_queue_depth, 1);

    let actions = h.tick(1000);
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Первый".to_owned(), "にばんめ".to_owned()])
    );
}

#[test]
fn manual_mode_does_not_force_a_minimum_visible_time() {
    let mut h = Harness::with_config(PipelineConfig {
        history_slots: 0,
        advance_mode: AdvanceMode::Manual,
        min_visible_ms: 10_000,
        ..config()
    });
    h.frame(0);
    h.text("いちばんめ");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Первый");

    h.frame(10);
    h.text("にばんめ");
    let actions = h.tick(500);
    let panel = h.panel(&actions).expect("manual mode advances immediately");
    assert_eq!(panel_texts(panel), ["にばんめ"]);
    let second = *h.tags.last().unwrap();
    h.translation_ok(second, "Второй");
}

#[test]
fn display_queue_overflow_drops_the_oldest_unseen_line() {
    let mut h = Harness::with_config(PipelineConfig {
        history_slots: 0,
        max_pending_lines: 1,
        ..config()
    });
    h.frame(0);
    h.text("いちばんめ");
    h.tick(500);

    h.frame(10);
    h.text("にばんめ");
    h.tick(500);

    h.frame(20);
    let actions = h.text("さんばんめ");
    let actions = [actions, h.tick(500)].concat();
    assert!(actions.iter().any(|action| matches!(
        action,
        PipelineAction::Status(StatusEvent::Error {
            stage: Stage::Pipeline,
            ..
        })
    )));
    assert_eq!(h.pipeline.diagnostics().display_drops, 1);
}

#[test]
fn placeholder_none_hides_a_pending_only_panel() {
    let mut h = Harness::with_config(PipelineConfig {
        placeholder: PlaceholderMode::None,
        ..config()
    });
    h.frame(0);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    assert!(h.panel(&actions).is_none());
    assert!(!has_hide(&actions));

    let tag = h.last_tag();
    let actions = h.translation_ok(tag, "Привет");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Привет".to_owned()])
    );
}

#[test]
fn evicted_translations_stay_available_as_context() {
    let mut h = Harness::with_config(PipelineConfig {
        history_slots: 0,
        min_visible_ms: 0,
        ..config()
    });
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Привет");

    h.text("さようなら世界です");
    let actions = h.tick(500);
    let request = actions
        .iter()
        .find_map(|action| match action {
            PipelineAction::Translate { request, .. } => Some(request),
            _ => None,
        })
        .expect("the next line request");
    assert_eq!(request.context().previous_lines().len(), 1);
    assert_eq!(
        request.context().previous_lines()[0].source(),
        "こんにちは世界です"
    );
    assert_eq!(
        request.context().previous_lines()[0].translation(),
        "Привет"
    );
}

#[test]
fn a_late_result_is_cached_for_the_next_session() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let first = h.last_tag();

    h.text("さようなら世界です");
    h.tick(500);
    let second = h.last_tag();

    // The first result arrives while a newer line is current: it is accepted
    // for its own slot and cached.
    let actions = h.translation_ok(first, "Привет");
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Привет".to_owned(), "さようなら世界です".to_owned()])
    );
    h.translation_ok(second, "До свидания");

    h.handle(PipelineEvent::Pause { now_ms: h.now });
    h.handle(PipelineEvent::Resume { now_ms: h.now });
    h.frame(3);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    assert_eq!(
        translate_actions(&actions),
        0,
        "the late result must be available from the cache"
    );
    assert_eq!(
        h.panel(&actions).map(panel_texts),
        Some(vec!["Привет".to_owned()])
    );
}

#[test]
fn a_result_from_a_stale_session_is_not_cached() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let stale = h.last_tag();

    h.handle(PipelineEvent::Pause { now_ms: h.now });
    h.handle(PipelineEvent::Resume { now_ms: h.now });
    let actions = h.translation_ok(stale, "поздний перевод");
    assert!(h.panel(&actions).is_none());
    assert!(h.pipeline.diagnostics().late_results >= 1);

    h.frame(4);
    h.text("こんにちは世界です");
    let actions = h.tick(500);
    assert_eq!(
        translate_actions(&actions),
        1,
        "a stale result must not populate the new session's cache"
    );
}

#[test]
fn diagnostics_track_lines_and_requests() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Привет");
    h.text("さようなら世界です");
    h.tick(500);
    let second = h.last_tag();
    h.translation_ok(second, "До свидания");

    let diagnostics = h.pipeline.diagnostics();
    assert_eq!(diagnostics.lines_recognized, 2);
    assert_eq!(diagnostics.lines_translated, 2);
    assert!(diagnostics.lines_displayed >= 2);
    assert_eq!(diagnostics.translation_in_flight, 0);
    assert_eq!(diagnostics.translation_queued, 0);
    assert_eq!(diagnostics.display_queue_depth, 0);
}

#[test]
fn diagnostics_track_overlay_events() {
    let mut h = Harness::new();
    h.handle(PipelineEvent::OverlayStats {
        render_ms: Some(12),
        superseded: 2,
    });
    h.handle(PipelineEvent::OverlayStats {
        render_ms: None,
        superseded: 3,
    });

    let diagnostics = h.pipeline.diagnostics();
    assert_eq!(diagnostics.overlay_renders, 1);
    assert_eq!(diagnostics.overlay_last_render_ms, Some(12));
    assert_eq!(diagnostics.overlay_superseded_updates, 5);
}

#[test]
fn multiline_diagnostics_track_blocks_merges_and_unmatched_fragments() {
    let mut blocks = Harness::new();
    blocks.frame(0);
    blocks.text("Top physical line\nBottom physical line");
    assert_eq!(blocks.pipeline.diagnostics().multiline_blocks, 1);

    let mut merged = Harness::new();
    merged.frame(0);
    merged.text("So listen, this is important...");
    merged.text("you no dick bullying wife beating piece of Italian shit.");
    assert_eq!(merged.pipeline.diagnostics().line_fragments_merged, 1);

    let mut unmatched = Harness::new();
    unmatched.frame(0);
    unmatched.text("So listen, this is important...");
    unmatched.text("What are you doing?");
    assert_eq!(unmatched.pipeline.diagnostics().line_fragments_unmatched, 1);
}

#[test]
fn two_line_block_is_one_dialogue_line_and_one_request() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("First physical line\nSecond physical line");

    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 1);
    assert_eq!(h.tags.len(), 1);
    assert_eq!(
        translate_source(&actions).as_deref(),
        Some("First physical line\nSecond physical line")
    );

    let tag = h.last_tag();
    let actions = h.translation_ok(tag, "Один перевод");
    let panel = h.panel(&actions).expect("translated panel");
    assert_eq!(panel_texts(panel), ["Один перевод"]);
}

#[test]
fn line_break_variant_before_translation_updates_the_requested_source() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("First physical line Second physical line");
    h.text("First physical line\nSecond physical line");

    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 1);
    assert_eq!(h.tags.len(), 1);
    assert_eq!(
        translate_source(&actions).as_deref(),
        Some("First physical line\nSecond physical line")
    );
}

#[test]
fn merged_fragments_reuse_the_existing_placeholder_slot() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("So listen, this is important...");
    let actions = h.tick(500);
    let panel = h.panel(&actions).expect("pending placeholder");
    assert_eq!(panel.len(), 1);
    assert_eq!(
        panel.current().unwrap().text(),
        "So listen, this is important..."
    );

    let actions = h.text("you no dick bullying wife beating piece of Italian shit.");
    let panel = h.panel(&actions).expect("updated pending placeholder");
    assert_eq!(panel.len(), 1);
    assert_eq!(
        panel.current().unwrap().text(),
        "So listen, this is important...\nyou no dick bullying wife beating piece of Italian shit."
    );
}

#[test]
fn line_break_variant_does_not_create_a_second_line_or_request() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("First physical line Second physical line");
    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 1);
    let tag = h.last_tag();
    h.translation_ok(tag, "Один перевод");

    let _ = h.text("First physical line\nSecond physical line");
    assert_eq!(h.tags.len(), 1);
    assert_eq!(h.pipeline.diagnostics().lines_recognized, 1);
}

#[test]
fn top_then_bottom_fragments_merge_into_one_line() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("So listen, this is important...");
    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 1);
    let first = h.last_tag();

    let actions = h.text("you no dick bullying wife beating piece of Italian shit.");
    assert!(cancel_for(&actions, first.seq, first.revision));

    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 1);
    assert_eq!(
        translate_source(&actions).as_deref(),
        Some(
            "So listen, this is important...\nyou no dick bullying wife beating piece of Italian shit."
        )
    );
}

#[test]
fn bottom_then_top_fragments_merge_in_reading_order() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("you no dick bullying wife beating piece of Italian shit.");
    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 1);
    let first = h.last_tag();

    let actions = h.text("So listen, this is important...");
    assert!(cancel_for(&actions, first.seq, first.revision));

    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 1);
    assert_eq!(
        translate_source(&actions).as_deref(),
        Some(
            "So listen, this is important...\nyou no dick bullying wife beating piece of Italian shit."
        )
    );
}

#[test]
fn independent_next_subtitle_is_not_merged_with_the_previous_line() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("Hello there.");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Привет.");

    h.text("What are you doing?");
    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 1);
    assert_eq!(h.tags.len(), 2);
    assert!(!cancel_for(&actions, first.seq, first.revision));
}

#[test]
fn fragment_outside_the_merge_window_starts_a_new_line() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("So listen, this is important...");
    h.tick(500);
    let first = h.last_tag();
    h.translation_ok(first, "Слушай...");
    h.tick(2000);

    h.text("you no dick bullying wife beating piece of Italian shit.");
    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 1);
    assert_eq!(h.tags.len(), 2);
    assert!(!cancel_for(&actions, first.seq, first.revision));
}

/// Feeds a frame's OCR result into the pipeline the way the real engine
/// produces it: through `overglot-ocr`'s assembly, which applies the English
/// lexical plausibility filter.
fn assemble_outcome(lines: &[(&str, f64)]) -> Result<OcrOutcome, OcrError> {
    let lines = lines
        .iter()
        .map(|(text, y)| overglot_ocr::text::TextLine::new(*text, 0.9, 10.0, *y))
        .collect();
    overglot_ocr::text::assemble(
        lines,
        &overglot_ocr::text::TextOptions {
            source_language: overglot_core::SourceLanguage::En,
            ..Default::default()
        },
    )
}

#[test]
fn lexical_garbage_never_reaches_translation_or_the_panel() {
    if !overglot_ocr::lexicon::lexicon_available() {
        eprintln!("skipping: lexicon not installed; run scripts/fetch-lexicon.sh");
        return;
    }
    let mut h = Harness::new();

    // The observed texture hallucinations arrive as no text at all.
    let garbage = assemble_outcome(&[("LC9028 IFONFSFNTINFI", 10.0)]).unwrap();
    assert_eq!(garbage, OcrOutcome::NoText);

    h.frame(0);
    let actions = h.ocr(Ok(garbage));
    assert_eq!(translate_actions(&actions), 0);
    assert!(h.panel(&actions).is_none());
    assert_eq!(h.pipeline.state(), PipelineState::Watching);
    h.tick(1000);
    assert_eq!(translate_actions(&h.tick(1000)), 0);
    assert!(h.pipeline.diagnostics().lines_recognized == 0);

    // Valid dialogue produced by the same path still translates.
    let dialogue = assemble_outcome(&[("Take out the Sindacco saboteurs!", 10.0)]).unwrap();
    let text = dialogue.text().expect("valid dialogue survives the filter");
    h.ocr(Ok(OcrOutcome::from_text(
        text,
        dialogue.confidence().unwrap(),
        dialogue.language().unwrap(),
    )
    .unwrap()));
    assert_eq!(h.pipeline.state(), PipelineState::Settling);
    let actions = h.tick(500);
    assert_eq!(translate_actions(&actions), 1);
    assert!(h.panel(&actions).is_some());
}

/// 6.1: per-line served engine, fallback attempt counts, and per-engine
/// failure reasons land in the runtime diagnostics.
#[test]
fn diagnostics_record_served_engine_fallbacks_and_failure_reasons() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();

    // The primary fails, the fallback serves the line.
    let failures = vec![overglot_app::translation_service::EngineFailure {
        engine: overglot_core::EngineKind::OpenAi,
        reason: "HTTP 500: broken endpoint".into(),
    }];
    h.translation_result_meta(
        tag,
        Ok("от запасного".into()),
        Some(overglot_core::EngineKind::Deepl),
        1,
        failures,
    );

    let diagnostics = h.pipeline.diagnostics();
    assert_eq!(
        diagnostics.served_by.get(&overglot_core::EngineKind::Deepl),
        Some(&1),
        "the serving engine is visible"
    );
    assert_eq!(diagnostics.fallback_attempts, 1);
    assert_eq!(diagnostics.fallback_served, 1, "deepl was not the primary");
    assert_eq!(
        diagnostics
            .engine_failures
            .get(&overglot_core::EngineKind::OpenAi),
        Some(&1)
    );
    assert_eq!(
        diagnostics
            .last_engine_failure
            .get(&overglot_core::EngineKind::OpenAi)
            .map(String::as_str),
        Some("HTTP 500: broken endpoint")
    );
}

/// 4.3: delivering a result for an engine whose key is not in the chain
/// stores nothing; every engine keeps its own entries and nothing clears the
/// store.
#[test]
fn a_serving_engine_outside_the_chain_stores_nothing_and_keeps_other_entries() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();

    // Seed the store with an entry under a different engine identity, then
    // deliver a result served by an engine outside the chain.
    let other_key = CacheKey {
        normalized_text: "строка из другого движка".into(),
        provider: "ollama:http://127.0.0.1:11434:m".into(),
        model: String::new(),
        source_language: Language::Ja,
        target_language: "ru".into(),
        prompt_fingerprint: "x".into(),
        prompt_options: "3:20".into(),
        game_notes: String::new(),
        prompt_identity: 0,
        engine: overglot_core::EngineKind::Ollama,
    };
    h.pipeline
        .cache_mut()
        .store(other_key, "ollama перевод".into());

    h.translation_result_meta(
        tag,
        Ok("текст".into()),
        Some(overglot_core::EngineKind::Bergamot),
        2,
        Vec::new(),
    );

    // The foreign entry survives untouched and the odd result is not cached.
    assert_eq!(h.pipeline.cache().len(), 1);
    assert_eq!(
        h.pipeline.cache().fuzzy_hits() + h.pipeline.cache().fuzzy_misses(),
        0
    );
}

/// 2.3 at the pipeline level: serving a line with the primary is the normal
/// path; a fallback-served line does not reorder the configured chain.
#[test]
fn a_fallback_served_line_does_not_reorder_the_chain() {
    let mut h = Harness::new();
    h.frame(0);
    h.text("こんにちは世界です");
    h.tick(500);
    let tag = h.last_tag();
    h.translation_result_meta(
        tag,
        Ok("от запасного".into()),
        Some(overglot_core::EngineKind::Deepl),
        1,
        Vec::new(),
    );

    let mut next = h.text("また別の行です");
    next.extend(h.tick(500));
    assert!(
        next.iter()
            .any(|action| matches!(action, PipelineAction::Translate { .. })),
        "the next line is dispatched through the configured chain again"
    );
}

#[test]
fn in_place_skips_blocks_removed_by_custom_filters() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        filter_patterns: vec![r"\bLC\s?\d{4}\b".into()],
        ..config()
    });
    h.frame(0);
    let outcome = OcrOutcome::from_text("LC5241\nGET IN THE CAR", 0.9, Language::En)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new("LC5241", 0.9, PixelRect::new(10, 10, 80, 30).unwrap()).unwrap(),
            OcrBlock::new(
                "GET IN THE CAR",
                0.9,
                PixelRect::new(10, 100, 180, 30).unwrap(),
            )
            .unwrap(),
        ]);
    let actions = h.ocr(Ok(outcome));
    assert_eq!(h.tags.len(), 1, "the filtered plate must not be translated");
    assert!(
        actions.iter().any(|action| matches!(
            action,
            PipelineAction::Translate { request, .. }
                if request.source_text() == "GET IN THE CAR"
        )),
        "only the dialogue block is sent to the translator"
    );
    let diagnostics = h.pipeline.diagnostics();
    assert_eq!(diagnostics.filter_fragments_removed, 1);
    assert_eq!(diagnostics.filtered_text_ignored, 1);
    assert_eq!(diagnostics.last_skip_reason, Some("filtered"));
}

#[test]
fn in_place_skips_implausible_blocks() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        ..config()
    });
    h.frame(0);
    let outcome = OcrOutcome::from_text("LC5241\n01:03\nGET IN THE CAR", 0.9, Language::En)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new("LC5241", 0.9, PixelRect::new(10, 10, 80, 30).unwrap()).unwrap(),
            OcrBlock::new("01:03", 0.9, PixelRect::new(10, 300, 80, 30).unwrap()).unwrap(),
            OcrBlock::new(
                "GET IN THE CAR",
                0.9,
                PixelRect::new(10, 100, 180, 30).unwrap(),
            )
            .unwrap(),
        ]);
    let actions = h.ocr(Ok(outcome));
    assert_eq!(
        h.tags.len(),
        1,
        "plates and HUD counters must not be translated"
    );
    assert!(
        actions.iter().any(|action| matches!(
            action,
            PipelineAction::Translate { request, .. }
                if request.source_text() == "GET IN THE CAR"
        )),
        "dialogue still reaches the translator"
    );
    let diagnostics = h.pipeline.diagnostics();
    assert_eq!(diagnostics.non_dialogue_ignored, 2);
    assert_eq!(diagnostics.last_skip_reason, Some("not-dialogue"));
}

#[test]
fn in_place_filters_fragments_inside_a_dialogue_block() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        filter_patterns: vec![r"\bLC\s?\d{4}\b".into()],
        ..config()
    });
    h.frame(0);
    let outcome = OcrOutcome::from_text("GET IN THE CAR LC 5241", 0.9, Language::En)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new(
                "GET IN THE CAR LC 5241",
                0.9,
                PixelRect::new(10, 100, 180, 30).unwrap(),
            )
            .unwrap(),
        ]);
    let actions = h.ocr(Ok(outcome));
    assert_eq!(h.tags.len(), 1);
    assert!(
        actions.iter().any(|action| matches!(
            action,
            PipelineAction::Translate { request, .. }
                if request.source_text() == "GET IN THE CAR"
        )),
        "the configured fragment is removed before translation"
    );
    assert_eq!(h.pipeline.diagnostics().filter_fragments_removed, 1);
    assert_eq!(h.pipeline.diagnostics().filtered_text_ignored, 0);
}

#[test]
fn in_place_keeps_short_labels_below_the_panel_minimum() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        min_text_chars: 15,
        ..config()
    });
    h.frame(0);
    let outcome = OcrOutcome::from_text("MAP", 0.9, Language::En)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new("MAP", 0.9, PixelRect::new(10, 10, 80, 30).unwrap()).unwrap(),
        ]);
    h.ocr(Ok(outcome));
    assert_eq!(
        h.tags.len(),
        1,
        "in-place mode translates labels shorter than the panel minimum"
    );
}

#[test]
fn in_place_repeated_rejected_frames_keep_the_first_hide_deadline() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        filter_patterns: vec![r"\bLC\s?\d{4}\b".into()],
        ..config()
    });
    h.frame(0);
    let rect = PixelRect::new(10, 100, 180, 30).unwrap();
    let dialogue = OcrOutcome::from_text("GET IN THE CAR", 0.9, Language::En)
        .unwrap()
        .with_blocks(vec![OcrBlock::new("GET IN THE CAR", 0.9, rect).unwrap()]);
    h.ocr(Ok(dialogue));
    let actions = h.translation_ok(h.tags[0], "Садись в машину");
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, PipelineAction::ShowInPlace(_))),
        "the dialogue card is shown first"
    );

    let garbage = || {
        OcrOutcome::from_text("LC5241", 0.9, Language::En)
            .unwrap()
            .with_blocks(vec![OcrBlock::new("LC5241", 0.9, rect).unwrap()])
    };
    h.ocr(Ok(garbage()));
    h.tick(400);
    h.ocr(Ok(garbage()));
    let actions = h.tick(100);
    assert!(
        has_hide(&actions),
        "repeated rejected frames must not extend the no-text grace period"
    );
}

#[test]
fn in_place_removes_a_visible_block_that_becomes_rejected() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        filter_patterns: vec![r"\bLC\s?\d{4}\b".into()],
        ..config()
    });
    h.frame(0);
    let first_rect = PixelRect::new(10, 100, 180, 30).unwrap();
    let first = OcrOutcome::from_text("GET IN THE CAR", 0.9, Language::En)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new("GET IN THE CAR", 0.9, first_rect).unwrap(),
        ]);
    h.ocr(Ok(first));
    h.translation_ok(h.tags[0], "Садись в машину");

    let next = OcrOutcome::from_text("LC5241\nWHERE TO", 0.9, Language::En)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new("LC5241", 0.9, first_rect).unwrap(),
            OcrBlock::new("WHERE TO", 0.9, PixelRect::new(10, 300, 180, 30).unwrap()).unwrap(),
        ]);
    let actions = h.ocr(Ok(next));
    assert!(
        actions.iter().any(|action| matches!(
            action,
            PipelineAction::Translate { request, .. }
                if request.source_text() == "WHERE TO"
        )),
        "the accepted block is still translated"
    );

    let actions = h.translation_ok(h.last_tag(), "Куда");
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("the accepted block is shown");
    assert_eq!(content.len(), 1);
    assert_eq!(content.blocks()[0].text(), "Куда");
    assert!(
        content
            .blocks()
            .iter()
            .all(|block| block.text() != "Садись в машину"),
        "the rejected block is gone from the visible content"
    );
}

#[test]
fn in_place_ignores_a_late_result_for_a_rejected_pending_block() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        filter_patterns: vec![r"\bLC\s?\d{4}\b".into()],
        ..config()
    });
    h.frame(0);
    let rect = PixelRect::new(10, 100, 180, 30).unwrap();
    let dialogue = OcrOutcome::from_text("GET IN THE CAR", 0.9, Language::En)
        .unwrap()
        .with_blocks(vec![OcrBlock::new("GET IN THE CAR", 0.9, rect).unwrap()]);
    h.ocr(Ok(dialogue));
    let tag = h.tags[0];

    let garbage = OcrOutcome::from_text("LC5241", 0.9, Language::En)
        .unwrap()
        .with_blocks(vec![OcrBlock::new("LC5241", 0.9, rect).unwrap()]);
    let actions = h.ocr(Ok(garbage));
    assert!(
        actions.iter().any(|action| matches!(
            action,
            PipelineAction::CancelTranslation { seq, .. } if *seq == tag.seq
        )),
        "the pending request of the rejected block is canceled"
    );

    let actions = h.translation_ok(tag, "Садись в машину");
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, PipelineAction::ShowInPlace(_))),
        "a late result for a rejected block is not rendered"
    );
    assert_eq!(h.pipeline.diagnostics().late_results, 1);
}

#[test]
fn stalled_in_place_translation_times_out_and_unblocks_the_queue() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        max_in_flight: 1,
        ..config()
    });
    h.frame(0);
    let outcome = OcrOutcome::from_text("最初の台詞\n二番目の台詞", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new("最初の台詞", 0.9, PixelRect::new(10, 100, 220, 40).unwrap()).unwrap(),
            OcrBlock::new(
                "二番目の台詞",
                0.9,
                PixelRect::new(10, 220, 220, 40).unwrap(),
            )
            .unwrap(),
        ]);
    h.ocr(Ok(outcome));
    assert_eq!(h.tags.len(), 1, "only one request fits in flight");
    let first = h.tags[0];

    let actions = h.tick(6_000);

    assert!(actions.iter().any(|action| matches!(
        action,
        PipelineAction::CancelTranslation { seq, revision: 0 } if *seq == first.seq
    )));
    assert_eq!(h.tags.len(), 2, "the queued line starts after the timeout");
    assert_eq!(h.pipeline.diagnostics().translation_timeouts, 1);
}

#[test]
fn in_place_mode_shows_ready_blocks_without_history() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        ..config()
    });
    h.frame(0);
    let blocks = vec![
        OcrBlock::new("名前", 0.9, PixelRect::new(10, 10, 80, 30).unwrap()).unwrap(),
        OcrBlock::new("レベル", 0.9, PixelRect::new(10, 100, 80, 30).unwrap()).unwrap(),
    ];
    let outcome = OcrOutcome::from_text("名前\nレベル", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(blocks);
    let actions = h.ocr(Ok(outcome));
    assert_eq!(h.tags.len(), 2);
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, PipelineAction::History(_))),
        "in-place mode must not record history"
    );

    let tags = h.tags.clone();
    let actions = h.translation_ok(tags[0], "Name");
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("first ready block should be shown");
    assert_eq!(content.len(), 1);
    assert_eq!(content.blocks()[0].text(), "Name");

    let actions = h.translation_ok(tags[1], "Level");
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("second ready block should be shown");
    assert_eq!(content.len(), 2);
    assert_eq!(content.blocks()[1].text(), "Level");
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, PipelineAction::History(_))),
        "in-place translations must stay out of the history reader"
    );

    let moved = PixelRect::new(14, 12, 84, 30).unwrap();
    let moved_outcome = OcrOutcome::from_text("名前\nレベル", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new("名前", 0.9, moved).unwrap(),
            OcrBlock::new("レベル", 0.9, PixelRect::new(10, 100, 80, 30).unwrap()).unwrap(),
        ]);
    let actions = h.ocr(Ok(moved_outcome));
    assert_eq!(h.tags.len(), 2, "moved blocks reuse their translations");
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, PipelineAction::ShowInPlace(_))),
        "pixel jitter with unchanged translations must not repaint"
    );

    let actions = h.ocr(Ok(OcrOutcome::NoText));
    assert!(
        !has_hide(&actions),
        "a single empty OCR frame must not hide in-place cards"
    );
    let actions = h.tick(499);
    assert!(
        !has_hide(&actions),
        "cards stay while OCR briefly misses the text"
    );
    let actions = h.tick(1);
    assert!(
        has_hide(&actions),
        "cards hide after the OCR miss grace period"
    );

    let mut bounded = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        max_in_flight: 2,
        settle_ms: 0,
        ..config()
    });
    bounded.frame(0);
    let blocks = (0..4)
        .map(|index| {
            OcrBlock::new(
                format!("a long standalone dialogue fragment number {index}"),
                0.9,
                PixelRect::new(10, 10 + index * 100, 80, 30).unwrap(),
            )
            .unwrap()
        })
        .collect();
    let outcome = OcrOutcome::from_text("labels", 0.9, Language::En)
        .unwrap()
        .with_blocks(blocks);
    bounded.ocr(Ok(outcome));
    assert_eq!(bounded.tags.len(), 2, "in-place requests respect the bound");
}

#[test]
fn in_place_translates_stacked_lines_as_one_block() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        ..config()
    });
    h.frame(0);
    let outcome = OcrOutcome::from_text("一行目\n二行目", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new("一行目", 0.9, PixelRect::new(10, 10, 180, 30).unwrap()).unwrap(),
            OcrBlock::new("二行目", 0.9, PixelRect::new(20, 50, 160, 30).unwrap()).unwrap(),
        ]);
    let actions = h.ocr(Ok(outcome));
    assert_eq!(
        h.tags.len(),
        1,
        "two stacked lines must be translated as one text"
    );
    let request = actions
        .iter()
        .find_map(|action| match action {
            PipelineAction::Translate { request, .. } => Some(request),
            _ => None,
        })
        .expect("one translation request");
    assert_eq!(request.source_text(), "一行目\n二行目");

    let actions = h.translation_ok(h.tags[0], "Одна общая реплика");
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("one translated card");
    assert_eq!(content.len(), 1);
    assert_eq!(content.blocks()[0].text(), "Одна общая реплика");
    assert_eq!(
        content.blocks()[0].rect(),
        PixelRect::new(10, 10, 180, 70).unwrap()
    );
}

#[test]
fn in_place_background_grouping_merges_dialogue_lines_on_one_plate() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        in_place_grouping: InPlaceGrouping::Background,
        settle_ms: 0,
        ..config()
    });
    h.frame_rgba(plate_frame(400, 200, [60, 45, 35], &[]));
    let outcome = OcrOutcome::from_text("一行目\n二行目", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new("一行目", 0.9, PixelRect::new(10, 20, 360, 30).unwrap()).unwrap(),
            OcrBlock::new("二行目", 0.9, PixelRect::new(20, 60, 340, 30).unwrap()).unwrap(),
        ]);

    let actions = h.ocr(Ok(outcome));

    assert_eq!(h.tags.len(), 1, "one plate is one request");
    assert_eq!(
        translate_source(&actions).as_deref(),
        Some("一行目\n二行目")
    );
}

#[test]
fn in_place_background_grouping_keeps_choice_bubbles_apart() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        in_place_grouping: InPlaceGrouping::Background,
        settle_ms: 0,
        ..config()
    });
    h.frame_rgba(plate_frame(
        400,
        200,
        [20, 20, 20],
        &[
            (PixelRect::new(10, 20, 360, 30).unwrap(), [245, 245, 245]),
            (PixelRect::new(20, 60, 340, 30).unwrap(), [245, 245, 245]),
        ],
    ));
    let outcome = OcrOutcome::from_text(
        "Did your father go to work?\nDo you do the cooking?",
        0.9,
        Language::En,
    )
    .unwrap()
    .with_blocks(vec![
        OcrBlock::new(
            "Did your father go to work?",
            0.9,
            PixelRect::new(10, 20, 360, 30).unwrap(),
        )
        .unwrap(),
        OcrBlock::new(
            "Do you do the cooking?",
            0.9,
            PixelRect::new(20, 60, 340, 30).unwrap(),
        )
        .unwrap(),
    ]);

    h.ocr(Ok(outcome));

    assert_eq!(h.tags.len(), 2, "separate bubbles are separate requests");
}

#[test]
fn in_place_background_grouping_keeps_a_name_apart_from_the_text() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        in_place_grouping: InPlaceGrouping::Background,
        settle_ms: 0,
        ..config()
    });
    h.frame_rgba(plate_frame(
        400,
        200,
        [60, 45, 35],
        &[(PixelRect::new(5, 15, 140, 35).unwrap(), [230, 150, 20])],
    ));
    let outcome = OcrOutcome::from_text("Nanako\nLet's eat.", 0.9, Language::En)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new("Nanako", 0.9, PixelRect::new(10, 20, 120, 20).unwrap()).unwrap(),
            OcrBlock::new("Let's eat.", 0.9, PixelRect::new(10, 50, 360, 30).unwrap()).unwrap(),
        ]);

    h.ocr(Ok(outcome));

    assert_eq!(h.tags.len(), 2, "the name keeps its own request");
}

#[test]
fn in_place_stale_ocr_result_does_not_consume_the_retained_frame() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        in_place_grouping: InPlaceGrouping::Background,
        settle_ms: 0,
        ..config()
    });
    h.frame_rgba(plate_frame(
        400,
        200,
        [20, 20, 20],
        &[
            (PixelRect::new(10, 20, 360, 30).unwrap(), [245, 245, 245]),
            (PixelRect::new(20, 60, 340, 30).unwrap(), [245, 245, 245]),
        ],
    ));
    let outcome = OcrOutcome::from_text(
        "Did your father go to work?\nDo you do the cooking?",
        0.9,
        Language::En,
    )
    .unwrap()
    .with_blocks(vec![
        OcrBlock::new(
            "Did your father go to work?",
            0.9,
            PixelRect::new(10, 20, 360, 30).unwrap(),
        )
        .unwrap(),
        OcrBlock::new(
            "Do you do the cooking?",
            0.9,
            PixelRect::new(20, 60, 340, 30).unwrap(),
        )
        .unwrap(),
    ]);
    let stale_generation = h.ocr_generation + 1;

    h.handle(PipelineEvent::OcrResult {
        now_ms: h.now,
        generation: stale_generation,
        outcome: Ok(outcome.clone()),
        duration_ms: 120,
    });
    assert!(h.tags.is_empty(), "a stale result is ignored");

    h.ocr(Ok(outcome));

    assert_eq!(
        h.tags.len(),
        2,
        "the retained frame still separates the bubbles"
    );
}

#[test]
fn in_place_grouped_lines_reconcile_without_a_second_request() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        in_place_grouping: InPlaceGrouping::Background,
        settle_ms: 0,
        ..config()
    });
    h.frame_rgba(plate_frame(400, 200, [60, 45, 35], &[]));
    let outcome = OcrOutcome::from_text("一行目\n二行目", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new("一行目", 0.9, PixelRect::new(10, 20, 360, 30).unwrap()).unwrap(),
            OcrBlock::new("二行目", 0.9, PixelRect::new(20, 60, 340, 30).unwrap()).unwrap(),
        ]);
    h.ocr(Ok(outcome.clone()));
    h.translation_ok(h.tags[0], "Одна общая реплика");

    h.ocr(Ok(outcome));

    assert_eq!(
        h.tags.len(),
        1,
        "the same grouped text and rectangle reuse the existing line"
    );
}

#[test]
fn in_place_ocr_variant_reuses_the_completed_card() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        linger_ms: 1000,
        ..config()
    });
    h.frame(0);
    let rect = PixelRect::new(10, 100, 180, 40).unwrap();
    let first = OcrOutcome::from_text("同じ台詞", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![OcrBlock::new("同じ台詞", 0.9, rect).unwrap()]);
    h.ocr(Ok(first));
    let first_actions = h.translation_ok(h.tags[0], "Первый перевод");
    let first_text = first_actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content.blocks()[0].text().to_owned()),
            _ => None,
        })
        .expect("first card");
    assert_eq!(first_text, "Первый перевод");

    let variant = OcrOutcome::from_text("同じ台詞。", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![OcrBlock::new("同じ台詞。", 0.9, rect).unwrap()]);
    let actions = h.ocr(Ok(variant));

    assert_eq!(h.tags.len(), 1, "the variant reuses the existing request");
    assert_eq!(h.pipeline.diagnostics().in_place_variants_matched, 1);
    assert!(
        !actions.iter().any(|action| matches!(
            action,
            PipelineAction::ShowInPlace(content) if content.previous().is_some()
        )),
        "the variant must not become a previous phrase"
    );
    let card_text = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content.blocks()[0].text().to_owned()),
            _ => None,
        })
        .unwrap_or_else(|| first_text.clone());
    assert_eq!(card_text, "Первый перевод");
}

#[test]
fn in_place_ocr_variant_keeps_the_pending_request_alive() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        ..config()
    });
    h.frame(0);
    let rect = PixelRect::new(10, 100, 180, 40).unwrap();
    let first = OcrOutcome::from_text("この台詞は長いです", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new("この台詞は長いです", 0.9, rect).unwrap(),
        ]);
    h.ocr(Ok(first));
    assert_eq!(h.tags.len(), 1);

    let variant = OcrOutcome::from_text("この台詞は長いでず", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new("この台詞は長いでず", 0.9, rect).unwrap(),
        ]);
    let actions = h.ocr(Ok(variant));

    assert_eq!(
        h.tags.len(),
        1,
        "the variant must not start a second request"
    );
    assert_eq!(translate_actions(&actions), 0);
    let actions = h.translation_ok(h.tags[0], "Единственный перевод");
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("the pending request still shows its card");
    assert_eq!(content.blocks()[0].text(), "Единственный перевод");
    assert!(content.previous().is_none());
}

#[test]
fn in_place_distinct_line_still_requests_a_second_translation() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        linger_ms: 1000,
        ..config()
    });
    h.frame(0);
    let rect = PixelRect::new(10, 100, 180, 40).unwrap();
    let first = OcrOutcome::from_text("最初の台詞", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![OcrBlock::new("最初の台詞", 0.9, rect).unwrap()]);
    h.ocr(Ok(first));
    h.translation_ok(h.tags[0], "Первая реплика");

    let second = OcrOutcome::from_text("二番目の台詞", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![OcrBlock::new("二番目の台詞", 0.9, rect).unwrap()]);
    h.ocr(Ok(second));

    assert_eq!(h.tags.len(), 2, "a different line starts a new request");
    let actions = h.translation_ok(h.tags[1], "Вторая реплика");
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("second card");
    assert_eq!(content.blocks()[0].text(), "Вторая реплика");
    assert_eq!(
        content.previous().expect("previous phrase").text(),
        "Первая реплика"
    );
}

#[test]
fn a_near_duplicate_long_in_place_line_reuses_the_cached_translation() {
    let mut h = Harness::with_cache(
        PipelineConfig {
            overlay_mode: OverlayMode::InPlace,
            in_place_grouping: InPlaceGrouping::Background,
            max_in_flight: 5,
            ..instant_config()
        },
        TranslationCache::new(64).with_fuzzy_lookup(FuzzyLookupConfig::default()),
    );
    h.frame_rgba(plate_frame(400, 400, [20, 20, 20], &[]));
    let rect = PixelRect::new(10, 20, 380, 100).unwrap();
    let first = "Alyth Thank you... but before you go. please take these coins -- in payment for all you've done sofar. And as promised, here's the key to the sewer gate. Be careful down there - there's bound to be worse things than sewer rats in those tunnels.";
    let second = "Alyth Thank you... but before you go, please take these coins -- in payment for all you've done so far. And as promised, here's the key to the sewer gate. Be careful down there - there's bound to be worse things than sewer rats in those tunnels. Please.";
    let outcome = |text: &str| {
        OcrOutcome::from_text(text, 0.9, Language::En)
            .unwrap()
            .with_blocks(vec![OcrBlock::new(text, 0.9, rect).unwrap()])
    };

    h.ocr(Ok(outcome(first)));
    assert_eq!(h.tags.len(), 1, "the first line starts one translation");
    h.translation_ok(h.tags[0], "Первый перевод");

    let actions = h.ocr(Ok(outcome(second)));
    assert_eq!(
        h.tags.len(),
        1,
        "a near-duplicate must not start another translation"
    );
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, PipelineAction::Translate { .. })),
        "the fuzzy cache serves the variant without a new request"
    );
}

#[test]
fn in_place_background_grouping_matches_a_persona_style_dialogue() {
    fn persona_config(grouping: InPlaceGrouping) -> PipelineConfig {
        PipelineConfig {
            overlay_mode: OverlayMode::InPlace,
            in_place_grouping: grouping,
            settle_ms: 0,
            max_in_flight: 5,
            ..config()
        }
    }

    fn persona_frame() -> Frame {
        plate_frame(
            400,
            260,
            [20, 20, 20],
            &[
                (PixelRect::new(10, 20, 380, 30).unwrap(), [245, 245, 245]),
                (PixelRect::new(10, 60, 360, 30).unwrap(), [245, 245, 245]),
                (PixelRect::new(10, 140, 380, 110).unwrap(), [60, 45, 35]),
                (PixelRect::new(10, 142, 140, 28).unwrap(), [230, 150, 20]),
            ],
        )
    }

    fn persona_outcome() -> OcrOutcome {
        OcrOutcome::from_text(
            "Did your father go to work?\nDo you do the cooking?\nNanako\n一行目\n二行目",
            0.9,
            Language::Ja,
        )
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new(
                "Did your father go to work?",
                0.9,
                PixelRect::new(10, 20, 380, 30).unwrap(),
            )
            .unwrap(),
            OcrBlock::new(
                "Do you do the cooking?",
                0.9,
                PixelRect::new(10, 60, 360, 30).unwrap(),
            )
            .unwrap(),
            OcrBlock::new("Nanako", 0.9, PixelRect::new(20, 150, 120, 20).unwrap()).unwrap(),
            OcrBlock::new("一行目", 0.9, PixelRect::new(20, 180, 360, 25).unwrap()).unwrap(),
            OcrBlock::new("二行目", 0.9, PixelRect::new(20, 215, 340, 25).unwrap()).unwrap(),
        ])
    }

    let mut h = Harness::with_config(persona_config(InPlaceGrouping::Background));
    h.frame_rgba(persona_frame());
    let outcome = persona_outcome();
    let actions = h.ocr(Ok(outcome.clone()));

    assert_eq!(
        h.tags.len(),
        4,
        "two bubbles, the name, and the merged dialogue are four cards"
    );
    assert!(
        actions.iter().any(|action| matches!(
            action,
            PipelineAction::Translate { request, .. }
                if request.source_text() == "一行目\n二行目"
        )),
        "the dialogue lines share one request"
    );
    for (index, tag) in h.tags.clone().into_iter().enumerate() {
        h.translation_ok(tag, &format!("Перевод {index}"));
    }
    let content = h
        .handle(PipelineEvent::Tick { now_ms: h.now })
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content.clone()),
            _ => None,
        });
    if let Some(content) = content {
        assert_eq!(content.len(), 4, "four separate in-place cards");
    }

    h.settings(persona_config(InPlaceGrouping::Nearby));
    h.frame_rgba(persona_frame());
    h.ocr(Ok(outcome));

    assert_eq!(
        h.tags.len(),
        6,
        "nearby merges the bubbles together and the name with the dialogue"
    );
}

#[test]
fn changing_the_grouping_mode_updates_the_running_pipeline() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        in_place_grouping: InPlaceGrouping::Nearby,
        settle_ms: 0,
        ..config()
    });
    h.frame_rgba(plate_frame(
        400,
        200,
        [20, 20, 20],
        &[
            (PixelRect::new(10, 20, 360, 30).unwrap(), [245, 245, 245]),
            (PixelRect::new(20, 60, 340, 30).unwrap(), [245, 245, 245]),
        ],
    ));
    let outcome = OcrOutcome::from_text(
        "Did your father go to work?\nDo you do the cooking?",
        0.9,
        Language::En,
    )
    .unwrap()
    .with_blocks(vec![
        OcrBlock::new(
            "Did your father go to work?",
            0.9,
            PixelRect::new(10, 20, 360, 30).unwrap(),
        )
        .unwrap(),
        OcrBlock::new(
            "Do you do the cooking?",
            0.9,
            PixelRect::new(20, 60, 340, 30).unwrap(),
        )
        .unwrap(),
    ]);
    h.ocr(Ok(outcome.clone()));
    assert_eq!(h.tags.len(), 1, "nearby merges the bubbles");

    h.settings(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        in_place_grouping: InPlaceGrouping::Background,
        settle_ms: 0,
        ..config()
    });
    h.frame_rgba(plate_frame(
        400,
        200,
        [20, 20, 20],
        &[
            (PixelRect::new(10, 20, 360, 30).unwrap(), [245, 245, 245]),
            (PixelRect::new(20, 60, 340, 30).unwrap(), [245, 245, 245]),
        ],
    ));
    h.ocr(Ok(outcome));

    assert_eq!(
        h.tags.len(),
        3,
        "the rebuilt pipeline uses background grouping"
    );
}

#[test]
fn in_place_keeps_the_previous_phrase_above_the_current_one() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        linger_ms: 1000,
        ..config()
    });
    h.frame(0);
    let first = OcrOutcome::from_text("最初の台詞", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new("最初の台詞", 0.9, PixelRect::new(10, 100, 180, 40).unwrap()).unwrap(),
        ]);
    h.ocr(Ok(first));
    h.translation_ok(h.tags[0], "Первая реплика");

    let second = OcrOutcome::from_text("二番目の台詞", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new(
                "二番目の台詞",
                0.9,
                PixelRect::new(10, 100, 180, 40).unwrap(),
            )
            .unwrap(),
        ]);
    h.ocr(Ok(second));
    let actions = h.translation_ok(h.tags[1], "Вторая реплика");
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("second card");
    assert_eq!(content.blocks()[0].text(), "Вторая реплика");
    let previous = content.previous().expect("previous phrase");
    assert_eq!(previous.text(), "Первая реплика");
    assert_eq!(previous.rect(), PixelRect::new(10, 100, 180, 40).unwrap());
    assert_eq!(content.previous_alpha(), Some(1.0));

    let actions = h.tick(120);
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("intermediate previous frame");
    assert_eq!(content.blocks()[0].text(), "Вторая реплика");
    let previous = content.previous().expect("previous phrase");
    assert_eq!(previous.rect(), PixelRect::new(10, 58, 180, 40).unwrap());
    assert_eq!(content.previous_alpha(), Some(0.5625));

    let actions = h.tick(120);
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("final previous frame");
    let previous = content.previous().expect("previous phrase");
    assert_eq!(previous.rect(), PixelRect::new(10, 52, 180, 40).unwrap());
    assert_eq!(content.previous_alpha(), Some(0.5));

    let actions = h.tick(759);
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, PipelineAction::ShowInPlace(_))),
        "previous phrase stays for its timeout"
    );
    let actions = h.tick(1);
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("same card without the expired previous phrase");
    assert_eq!(content.blocks()[0].text(), "Вторая реплика");
    assert!(content.previous().is_none());
}

#[test]
fn in_place_defers_the_next_line_until_the_previous_transition_ends() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        linger_ms: 1000,
        ..config()
    });
    h.frame(0);
    let first = OcrOutcome::from_text("最初の台詞", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new("最初の台詞", 0.9, PixelRect::new(10, 100, 180, 40).unwrap()).unwrap(),
        ]);
    h.ocr(Ok(first));
    h.translation_ok(h.tags[0], "Первая реплика");

    let second = OcrOutcome::from_text("二番目の台詞", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new(
                "二番目の台詞",
                0.9,
                PixelRect::new(10, 100, 180, 40).unwrap(),
            )
            .unwrap(),
        ]);
    h.ocr(Ok(second));
    h.translation_ok(h.tags[1], "Вторая реплика");

    h.tick(120);
    let third = OcrOutcome::from_text("三番目の台詞", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new(
                "三番目の台詞",
                0.9,
                PixelRect::new(10, 100, 180, 40).unwrap(),
            )
            .unwrap(),
        ]);
    h.ocr(Ok(third));
    let actions = h.translation_ok(h.tags[2], "Третья реплика");
    for action in &actions {
        if let PipelineAction::ShowInPlace(content) = action {
            assert_eq!(content.blocks()[0].text(), "Вторая реплика");
        }
    }

    let actions = h.tick(119);
    for action in &actions {
        if let PipelineAction::ShowInPlace(content) = action {
            assert_eq!(content.blocks()[0].text(), "Вторая реплика");
        }
    }

    let actions = h.tick(1);
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("the deferred third card");
    assert_eq!(content.blocks()[0].text(), "Третья реплика");
    let previous = content.previous().expect("second card becomes previous");
    assert_eq!(previous.text(), "Вторая реплика");
    assert_eq!(previous.rect(), PixelRect::new(10, 100, 180, 40).unwrap());
    assert_eq!(content.previous_alpha(), Some(1.0));
}

#[test]
fn in_place_menu_is_ignored_then_dialogue_returns_to_cards() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        ..config()
    });
    h.frame(0);
    let labels = [
        ("MAP", 10, 10),
        ("BRIEF", 130, 10),
        ("GAME", 250, 10),
        ("STATS", 370, 10),
        ("CONTROLS", 10, 60),
        ("AUDIO", 170, 60),
        ("DISPLAY", 290, 60),
    ];
    let blocks = labels
        .iter()
        .map(|(text, x, y)| {
            OcrBlock::new(*text, 0.9, PixelRect::new(*x, *y, 100, 30).unwrap()).unwrap()
        })
        .collect();
    let outcome = OcrOutcome::from_text("menu", 0.9, Language::En)
        .unwrap()
        .with_blocks(blocks);
    let actions = h.ocr(Ok(outcome));
    assert!(h.tags.is_empty(), "menu items must not be translated");
    assert!(
        !actions.iter().any(|action| matches!(
            action,
            PipelineAction::ShowPanel(_) | PipelineAction::ShowInPlace(_)
        )),
        "menu must draw nothing"
    );

    let dialogue = OcrOutcome::from_text("会話\n続き", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![
            OcrBlock::new("会話", 0.9, PixelRect::new(10, 300, 180, 30).unwrap()).unwrap(),
            OcrBlock::new("続き", 0.9, PixelRect::new(20, 340, 160, 30).unwrap()).unwrap(),
        ]);
    let _ = h.ocr(Ok(dialogue));
    let tag = *h.tags.last().unwrap();
    let actions = h.translation_ok(tag, "Реплика");
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("dialogue returns to in-place cards");
    assert_eq!(content.len(), 1);
}

#[test]
fn in_place_keeps_each_dialogue_visible_for_the_minimum_time() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        min_visible_ms: 1000,
        ..config()
    });
    h.frame(0);
    let rect = PixelRect::new(10, 10, 180, 30).unwrap();
    let first = OcrOutcome::from_text("最初", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![OcrBlock::new("最初", 0.9, rect).unwrap()]);
    let _ = h.ocr(Ok(first));
    let actions = h.translation_ok(h.tags[0], "Первый");
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, PipelineAction::ShowInPlace(_))),
        "the first card is shown immediately"
    );

    let second = OcrOutcome::from_text("次", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![OcrBlock::new("次", 0.9, rect).unwrap()]);
    let _ = h.ocr(Ok(second));
    let actions = h.translation_ok(h.tags[1], "Второй");
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, PipelineAction::ShowInPlace(_))),
        "the next dialogue waits for the visible minimum"
    );

    let actions = h.tick(999);
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, PipelineAction::ShowInPlace(_)))
    );
    let actions = h.tick(1);
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("the queued dialogue is shown after the minimum");
    assert_eq!(content.blocks()[0].text(), "Второй");
}

#[test]
fn in_place_keeps_the_largest_card_size_for_a_quick_dialogue_chain() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        min_visible_ms: 1000,
        ..config()
    });
    h.frame(0);
    let large = PixelRect::new(10, 10, 180, 70).unwrap();
    let small = PixelRect::new(10, 10, 180, 30).unwrap();
    let first = OcrOutcome::from_text("最初", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![OcrBlock::new("最初", 0.9, large).unwrap()]);
    let _ = h.ocr(Ok(first));
    let actions = h.translation_ok(h.tags[0], "Первый");
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("first card");
    assert_eq!(content.blocks()[0].rect(), large);

    let second = OcrOutcome::from_text("次", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![OcrBlock::new("次", 0.9, small).unwrap()]);
    let _ = h.ocr(Ok(second));
    let _ = h.translation_ok(h.tags[1], "Второй");
    let actions = h.tick(1000);
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("second card");
    assert_eq!(
        content.blocks()[0].rect(),
        large,
        "a quick next line keeps the largest card size"
    );

    let third = OcrOutcome::from_text("三", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![OcrBlock::new("三", 0.9, small).unwrap()]);
    let _ = h.ocr(Ok(third));
    let _ = h.translation_ok(h.tags[2], "Третий");
    let actions = h.tick(1000);
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("third card");
    assert_eq!(
        content.blocks()[0].rect(),
        large,
        "the maximum survives a continuous chain"
    );

    let _ = h.ocr(Ok(OcrOutcome::NoText));
    let _ = h.tick(2000);
    let fourth = OcrOutcome::from_text("四", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![OcrBlock::new("四", 0.9, small).unwrap()]);
    let _ = h.ocr(Ok(fourth));
    let actions = h.translation_ok(h.tags[3], "Четвёртый");
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("fourth card after a pause");
    assert_eq!(
        content.blocks()[0].rect(),
        small,
        "the max size resets once the dialogue stopped"
    );
}

#[test]
fn in_place_releases_the_largest_size_after_the_visible_timeout() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        min_visible_ms: 1000,
        ..config()
    });
    h.frame(0);
    let large = PixelRect::new(10, 10, 180, 70).unwrap();
    let small = PixelRect::new(10, 10, 180, 30).unwrap();
    let first = OcrOutcome::from_text("最初", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![OcrBlock::new("最初", 0.9, large).unwrap()]);
    let _ = h.ocr(Ok(first));
    let _ = h.translation_ok(h.tags[0], "Первый");

    let _ = h.tick(1200);
    let second = OcrOutcome::from_text("次", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![OcrBlock::new("次", 0.9, small).unwrap()]);
    let _ = h.ocr(Ok(second));
    let actions = h.translation_ok(h.tags[1], "Второй");
    let content = actions
        .iter()
        .rev()
        .find_map(|action| match action {
            PipelineAction::ShowInPlace(content) => Some(content),
            _ => None,
        })
        .expect("second card after the visible timeout");
    assert_eq!(
        content.blocks()[0].rect(),
        small,
        "the largest size expires together with the visible timeout"
    );
}

#[test]
fn in_place_does_not_hide_before_the_minimum_visible_time() {
    let mut h = Harness::with_config(PipelineConfig {
        overlay_mode: OverlayMode::InPlace,
        settle_ms: 0,
        min_visible_ms: 1000,
        ..config()
    });
    h.frame(0);
    let rect = PixelRect::new(10, 10, 180, 30).unwrap();
    let outcome = OcrOutcome::from_text("最初", 0.9, Language::Ja)
        .unwrap()
        .with_blocks(vec![OcrBlock::new("最初", 0.9, rect).unwrap()]);
    let _ = h.ocr(Ok(outcome));
    let _ = h.translation_ok(h.tags[0], "Первый");

    let actions = h.ocr(Ok(OcrOutcome::NoText));
    assert!(!has_hide(&actions));
    let _ = h.tick(300);
    let _ = h.ocr(Ok(OcrOutcome::NoText));
    let actions = h.tick(699);
    assert!(
        !has_hide(&actions),
        "the 500 ms OCR grace must not cut the visible minimum short"
    );
    let actions = h.tick(1);
    assert!(
        has_hide(&actions),
        "repeated misses must not extend the hide deadline forever"
    );
}
