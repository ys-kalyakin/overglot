//! Static-content idle lock and adaptive sampling cadence.
//!
//! Entry into the idle lock is driven by text stability: when recognized text
//! stays similar across the configured number of consecutive OCR passes, OCR
//! and translation work stop while the overlay keeps its last state. Release
//! is driven by the region change score with hysteresis: the enter threshold
//! defines a quiet sample for the sampling ladder, the strictly higher unlock
//! threshold defines a real change that releases the lock, and scores between
//! the two hold the current state. The sampling ladder stretches the interval
//! through quiet streaks and answers a change returning from deep stillness
//! with a fast-detection burst at the active interval.

use super::heuristics::text_similarity;

/// Tuning for the idle lock and the sampling ladder. Mapped from the global
/// pipeline settings, the per-profile static-content toggle, and the capture
/// fps.
#[derive(Clone, Debug, PartialEq)]
pub struct IdleParams {
    /// The per-profile static-content idle toggle. When off, the controller
    /// never locks and the sampling interval stays at the active cadence.
    pub enabled: bool,
    /// Change score below which a sample counts as quiet.
    pub enter_threshold: f32,
    /// Change score above which a sample is a real change. Must exceed
    /// `enter_threshold`.
    pub unlock_threshold: f32,
    /// Normalized similarity for two OCR passes to count as the same text.
    pub text_similarity: f32,
    /// Consecutive similar OCR passes required to lock.
    pub passes: u32,
    /// The lock cannot release before this much idle time has passed.
    pub min_idle_ms: u64,
    /// Sampling interval at the idle ladder level.
    pub idle_sample_ms: u64,
    /// Sampling interval at the deep-idle ladder level.
    pub deep_sample_ms: u64,
    /// Samples taken at the active interval after a change returns from deep
    /// stillness.
    pub burst_samples: u32,
    /// The active sampling interval, derived from the capture fps.
    pub active_sample_ms: u64,
}

impl Default for IdleParams {
    fn default() -> Self {
        Self {
            enabled: false,
            enter_threshold: 0.01,
            unlock_threshold: 0.02,
            text_similarity: 0.95,
            passes: 3,
            min_idle_ms: 250,
            idle_sample_ms: 1500,
            deep_sample_ms: 6000,
            burst_samples: 8,
            active_sample_ms: 250,
        }
    }
}

/// Quiet samples before the ladder stretches to the idle level.
const IDLE_AFTER_SAMPLES: u32 = 4;
/// Quiet samples before the ladder reaches deep idle.
const DEEP_AFTER_SAMPLES: u32 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LadderLevel {
    Active,
    Idle,
    DeepIdle,
}

/// What the pipeline should do with an observed frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameDecision {
    /// Process the frame through the normal gate logic.
    Process,
    /// The idle lock holds: skip OCR dispatch and drop queued frames.
    SkipLocked,
}

/// The idle lock and sampling ladder state for one dialogue session.
#[derive(Debug)]
pub struct IdleController {
    params: IdleParams,
    locked: bool,
    locked_since_ms: Option<u64>,
    /// Set when a real change arrives while locked; the lock releases once
    /// the minimum idle time has also passed and the band has gone quiet.
    unlock_pending: bool,
    /// A quiet frame arrived after the latched change.
    unlock_quiet: bool,
    similar_passes: u32,
    last_ocr_text: Option<String>,
    quiet_samples: u32,
    burst_remaining: u32,
    bursts_started: u64,
}

impl IdleController {
    pub fn new(params: IdleParams) -> Self {
        Self {
            params,
            locked: false,
            locked_since_ms: None,
            unlock_pending: false,
            unlock_quiet: false,
            similar_passes: 0,
            last_ocr_text: None,
            quiet_samples: 0,
            burst_remaining: 0,
            bursts_started: 0,
        }
    }

    pub fn is_locked(&self) -> bool {
        self.locked
    }

    pub fn bursts_started(&self) -> u64 {
        self.bursts_started
    }

    /// Time the current lock has been held, while it is held.
    pub fn lock_age_ms(&self, now_ms: u64) -> Option<u64> {
        self.locked_since_ms
            .map(|since| now_ms.saturating_sub(since))
    }

    /// Clears the lock, the streaks, and the burst. Called wherever the
    /// dialogue session resets: pause, resume, region change, source end,
    /// and shutdown.
    pub fn reset(&mut self) {
        self.locked = false;
        self.locked_since_ms = None;
        self.unlock_pending = false;
        self.unlock_quiet = false;
        self.similar_passes = 0;
        self.last_ocr_text = None;
        self.quiet_samples = 0;
        self.burst_remaining = 0;
    }

    /// Feeds the change score of one forwarded frame into the ladder and the
    /// release check.
    pub fn observe_frame(&mut self, now_ms: u64, score: f32) -> FrameDecision {
        if !self.params.enabled {
            return FrameDecision::Process;
        }
        if self.burst_remaining > 0 {
            self.burst_remaining -= 1;
        }
        let real_change = score > self.params.unlock_threshold;
        let quiet = score <= self.params.enter_threshold;
        if self.locked {
            if real_change {
                self.unlock_pending = true;
                self.unlock_quiet = false;
                if self.ladder_level() == LadderLevel::DeepIdle && self.params.burst_samples > 0 {
                    self.burst_remaining = self.params.burst_samples;
                    self.bursts_started += 1;
                }
                self.quiet_samples = 0;
            } else if quiet {
                self.quiet_samples += 1;
                if self.unlock_pending {
                    self.unlock_quiet = true;
                }
            }
            if self.unlock_pending && self.unlock_quiet && self.min_idle_elapsed(now_ms) {
                self.release();
                return FrameDecision::Process;
            }
            return FrameDecision::SkipLocked;
        }
        if real_change {
            let was_still = self.ladder_level() == LadderLevel::DeepIdle;
            self.quiet_samples = 0;
            if was_still && self.params.burst_samples > 0 {
                self.burst_remaining = self.params.burst_samples;
                self.bursts_started += 1;
            }
        } else if quiet {
            self.quiet_samples += 1;
        }
        FrameDecision::Process
    }

    /// Runs the release check between frames so a latched change releases as
    /// soon as the minimum idle time has passed.
    pub fn tick(&mut self, now_ms: u64) {
        if !self.params.enabled || !self.locked || !self.unlock_pending || !self.unlock_quiet {
            return;
        }
        if self.min_idle_elapsed(now_ms) {
            self.release();
        }
    }

    /// Feeds one OCR result into the pass streak. `None` (no text) resets the
    /// streak. Returns true when this pass entered the idle lock.
    pub fn note_ocr_text(&mut self, now_ms: u64, text: Option<&str>) -> bool {
        if !self.params.enabled {
            return false;
        }
        let Some(text) = text.map(str::trim).filter(|text| !text.is_empty()) else {
            self.similar_passes = 0;
            self.last_ocr_text = None;
            return false;
        };
        let similar = self
            .last_ocr_text
            .as_deref()
            .is_some_and(|previous| text_similarity(previous, text) >= self.params.text_similarity);
        if !similar && self.quiet_samples >= DEEP_AFTER_SAMPLES {
            // New text is dialogue, not a static screen: do not stretch the
            // cadence past the idle interval while lines keep changing.
            self.quiet_samples = IDLE_AFTER_SAMPLES;
        }
        self.similar_passes = if similar { self.similar_passes + 1 } else { 1 };
        self.last_ocr_text = Some(text.to_owned());
        if self.locked || self.similar_passes < self.params.passes {
            return false;
        }
        self.locked = true;
        self.locked_since_ms = Some(now_ms);
        self.unlock_pending = false;
        self.unlock_quiet = false;
        true
    }

    /// The interval between OCR probes. Capture forwarding keeps its own
    /// configured cadence and is not paced by this value.
    pub fn ocr_probe_interval_ms(&self) -> u64 {
        if !self.params.enabled {
            return self.params.active_sample_ms;
        }
        if self.burst_remaining > 0 {
            return self.params.active_sample_ms;
        }
        match self.ladder_level() {
            LadderLevel::Active => self.params.active_sample_ms,
            LadderLevel::Idle => self.params.idle_sample_ms,
            LadderLevel::DeepIdle => self.params.deep_sample_ms,
        }
    }

    fn min_idle_elapsed(&self, now_ms: u64) -> bool {
        self.locked_since_ms
            .is_some_and(|since| now_ms.saturating_sub(since) >= self.params.min_idle_ms)
    }

    fn ladder_level(&self) -> LadderLevel {
        if self.quiet_samples >= DEEP_AFTER_SAMPLES {
            LadderLevel::DeepIdle
        } else if self.quiet_samples >= IDLE_AFTER_SAMPLES {
            LadderLevel::Idle
        } else {
            LadderLevel::Active
        }
    }

    fn release(&mut self) {
        self.locked = false;
        self.locked_since_ms = None;
        self.unlock_pending = false;
        self.unlock_quiet = false;
        self.similar_passes = 0;
        self.last_ocr_text = None;
        self.quiet_samples = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> IdleParams {
        IdleParams {
            enabled: true,
            ..IdleParams::default()
        }
    }

    fn controller() -> IdleController {
        IdleController::new(params())
    }

    /// Three similar OCR passes below the unlock threshold lock the controller.
    fn lock_with_similar_passes(controller: &mut IdleController, now_ms: u64) -> bool {
        let mut entered = false;
        for _ in 0..params().passes {
            controller.observe_frame(now_ms, 0.001);
            entered = controller.note_ocr_text(now_ms, Some("Загруженное меню игры"));
        }
        entered
    }

    #[test]
    fn enters_idle_after_configured_similar_passes() {
        let mut idle = controller();
        assert!(lock_with_similar_passes(&mut idle, 1000));
        assert!(idle.is_locked());
    }

    #[test]
    fn does_not_enter_when_disabled() {
        let disabled = IdleParams {
            enabled: false,
            ..IdleParams::default()
        };
        let active = disabled.active_sample_ms;
        let mut idle = IdleController::new(disabled);
        for _ in 0..5 {
            idle.note_ocr_text(1000, Some("Загруженное меню игры"));
        }
        assert!(!idle.is_locked());
        assert_eq!(idle.ocr_probe_interval_ms(), active);
    }

    #[test]
    fn dissimilar_text_resets_the_pass_streak() {
        let mut idle = controller();
        idle.note_ocr_text(100, Some("Первая строка длинная"));
        idle.note_ocr_text(200, Some("Первая строка длинная"));
        // A genuinely different line restarts the streak.
        idle.note_ocr_text(300, Some("Совсем другой текст здесь"));
        assert_eq!(idle.ocr_probe_interval_ms(), params().active_sample_ms);
        idle.note_ocr_text(400, Some("Совсем другой текст здесь"));
        idle.note_ocr_text(500, Some("Совсем другой текст здесь"));
        assert!(idle.is_locked());
    }

    #[test]
    fn changing_text_does_not_stay_in_deep_idle() {
        let mut idle = controller();
        for sample in 0..DEEP_AFTER_SAMPLES {
            idle.observe_frame(u64::from(sample) * 100, 0.001);
        }
        assert_eq!(idle.ocr_probe_interval_ms(), params().deep_sample_ms);
        idle.note_ocr_text(2000, Some("Первая строка длинная"));
        idle.note_ocr_text(2100, Some("Совсем другой текст здесь"));
        assert_eq!(idle.ocr_probe_interval_ms(), params().idle_sample_ms);
    }

    #[test]
    fn empty_text_resets_the_pass_streak() {
        let mut idle = controller();
        idle.note_ocr_text(100, Some("Первая строка длинная"));
        idle.note_ocr_text(200, Some("Первая строка длинная"));
        idle.note_ocr_text(300, None);
        idle.note_ocr_text(400, Some("Первая строка длинная"));
        assert!(!idle.is_locked());
        idle.note_ocr_text(500, Some("Первая строка длинная"));
        assert!(!idle.is_locked());
        idle.note_ocr_text(600, Some("Первая строка длинная"));
        assert!(idle.is_locked());
    }

    #[test]
    fn animated_frames_still_enter_idle() {
        let mut idle = controller();
        // Every sample changes enough to rerun OCR (above the gate noise
        // floor), yet the text stays the same.
        for sample in 0..params().passes {
            let now_ms = 100 * u64::from(sample) + 100;
            idle.observe_frame(now_ms, 0.008);
            idle.note_ocr_text(now_ms, Some("Диалог в кинематографичном кадре"));
        }
        assert!(idle.is_locked());
    }

    #[test]
    fn real_change_does_not_block_text_driven_entry() {
        let mut idle = controller();
        idle.note_ocr_text(100, Some("Первая строка длинная"));
        idle.note_ocr_text(200, Some("Первая строка длинная"));
        // The pass streak is text-driven: a real change between passes does
        // not reset it when the recognized text stays similar.
        idle.observe_frame(300, params().unlock_threshold + 0.01);
        idle.note_ocr_text(300, Some("Первая строка длинная"));
        assert!(idle.is_locked());
    }

    #[test]
    fn releases_after_unlock_threshold_and_min_idle() {
        let mut idle = controller();
        assert!(lock_with_similar_passes(&mut idle, 1000));
        // Below the unlock threshold the lock holds.
        assert_eq!(
            idle.observe_frame(2000, params().enter_threshold),
            FrameDecision::SkipLocked
        );
        assert!(idle.is_locked());
        // A real change after the minimum idle time latches the release; the
        // band must then settle before the lock opens.
        assert_eq!(
            idle.observe_frame(4000, params().unlock_threshold + 0.01),
            FrameDecision::SkipLocked
        );
        assert!(idle.is_locked());
        assert_eq!(idle.observe_frame(4100, 0.0), FrameDecision::Process);
        assert!(!idle.is_locked());
    }

    #[test]
    fn change_before_min_idle_latches_and_releases_later() {
        let mut idle = controller();
        assert!(lock_with_similar_passes(&mut idle, 1000));
        // A real change arrives before the minimum idle time: the lock holds.
        assert_eq!(
            idle.observe_frame(1500, params().unlock_threshold + 0.01),
            FrameDecision::SkipLocked
        );
        assert!(idle.is_locked());
        // The change has latched, so quiet frames after the minimum idle time
        // still release the lock instead of deadlocking it.
        assert_eq!(idle.observe_frame(3500, 0.0), FrameDecision::Process);
        assert!(!idle.is_locked());
    }

    #[test]
    fn tick_releases_a_latched_lock() {
        let mut idle = controller();
        assert!(lock_with_similar_passes(&mut idle, 1000));
        idle.observe_frame(1100, params().unlock_threshold + 0.01);
        idle.observe_frame(1200, 0.0);
        assert!(idle.is_locked());
        idle.tick(1240);
        assert!(idle.is_locked());
        idle.tick(1300);
        assert!(!idle.is_locked());
    }

    #[test]
    fn hysteresis_band_holds_the_state() {
        let mut idle = controller();
        assert!(lock_with_similar_passes(&mut idle, 1000));
        let band = (params().enter_threshold + params().unlock_threshold) / 2.0;
        // Band scores neither release the lock nor stretch the ladder.
        for sample in 1..10u64 {
            assert_eq!(
                idle.observe_frame(1000 + sample * 100, band),
                FrameDecision::SkipLocked
            );
        }
        assert!(idle.is_locked());
        assert_eq!(idle.ocr_probe_interval_ms(), params().active_sample_ms);
    }

    #[test]
    fn locked_frames_skip_until_released() {
        let mut idle = controller();
        assert!(lock_with_similar_passes(&mut idle, 1000));
        assert_eq!(idle.observe_frame(1100, 0.001), FrameDecision::SkipLocked);
        assert_eq!(idle.observe_frame(1200, 0.5), FrameDecision::SkipLocked);
        assert_eq!(idle.observe_frame(1300, 0.0), FrameDecision::Process);
        assert!(!idle.is_locked());
    }

    #[test]
    fn reset_clears_the_lock_and_streaks() {
        let mut idle = controller();
        assert!(lock_with_similar_passes(&mut idle, 1000));
        idle.observe_frame(1500, params().unlock_threshold + 0.01);
        idle.reset();
        assert!(!idle.is_locked());
        assert_eq!(idle.ocr_probe_interval_ms(), params().active_sample_ms);
        // The pass streak starts over after a reset.
        idle.note_ocr_text(2000, Some("Загруженное меню игры"));
        idle.note_ocr_text(2100, Some("Загруженное меню игры"));
        assert!(!idle.is_locked());
    }

    #[test]
    fn ladder_stretches_and_bursts_after_deep_stillness() {
        let mut idle = controller();
        let active = params().active_sample_ms;
        assert_eq!(idle.ocr_probe_interval_ms(), active);
        for sample in 1..=IDLE_AFTER_SAMPLES {
            idle.observe_frame(u64::from(sample) * 100, 0.0);
        }
        assert_eq!(idle.ocr_probe_interval_ms(), params().idle_sample_ms);
        for sample in 1..=DEEP_AFTER_SAMPLES {
            idle.observe_frame(1000 + u64::from(sample) * 100, 0.0);
        }
        assert_eq!(idle.ocr_probe_interval_ms(), params().deep_sample_ms);

        // A real change after deep stillness starts a fast-detection burst.
        idle.observe_frame(4000, params().unlock_threshold + 0.01);
        assert_eq!(idle.bursts_started(), 1);
        assert_eq!(idle.ocr_probe_interval_ms(), active);
        // The burst lasts the configured number of samples, then the ladder
        // re-stretches.
        for _ in 0..params().burst_samples {
            idle.observe_frame(4100, 0.0);
        }
        assert_eq!(idle.ocr_probe_interval_ms(), params().idle_sample_ms);
    }

    #[test]
    fn band_frames_hold_the_ladder_level() {
        let mut idle = controller();
        for sample in 1..=IDLE_AFTER_SAMPLES {
            idle.observe_frame(u64::from(sample) * 100, 0.0);
        }
        assert_eq!(idle.ocr_probe_interval_ms(), params().idle_sample_ms);
        let band = (params().enter_threshold + params().unlock_threshold) / 2.0;
        idle.observe_frame(1000, band);
        assert_eq!(idle.ocr_probe_interval_ms(), params().idle_sample_ms);
        // Quiet samples accumulate past the band into the deep-idle level.
        for sample in 2..=DEEP_AFTER_SAMPLES {
            idle.observe_frame(1000 + u64::from(sample) * 100, 0.0);
        }
        assert_eq!(idle.ocr_probe_interval_ms(), params().deep_sample_ms);
    }

    #[test]
    fn disabled_ladder_stays_at_the_active_interval() {
        let disabled = IdleParams {
            enabled: false,
            ..IdleParams::default()
        };
        let active = disabled.active_sample_ms;
        let mut idle = IdleController::new(disabled);
        for sample in 1..=50u64 {
            idle.observe_frame(sample * 100, 0.0);
        }
        assert_eq!(idle.ocr_probe_interval_ms(), active);
    }
}
