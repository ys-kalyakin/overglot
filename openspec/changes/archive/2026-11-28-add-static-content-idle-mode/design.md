# Design

## Context

The pipeline is a single-threaded actor (`Pipeline` in `crates/overglot-app/src/pipeline/state.rs`) fed events by `Runtime::run()` (`crates/overglot-app/src/runtime/mod.rs:166`), which wakes every 20 ms (`recv_timeout`), polls capture, and forwards frames from a latest-frame-only slot (`runtime/capture.rs:385`). The fixed cadence is the PipeWire framerate (`capture.fps`, default 4, enforced as a GStreamer framerate in `crates/overglot-capture/src/portal.rs:506`); changing it restarts the capture session, which the proposal forbids. `FrameGate` (`pipeline/gate.rs`) already computes a graded signal — the fraction of downsampled grayscale samples whose luminance differs by more than 16 — and hardcodes a boolean tolerance of `0.002` at the construction site (`state.rs:279`). OCR runs only on gate-accepted frames; results flow back as `PipelineEvent::OcrResult`. `PipelineEvent::Tick` drives settling, display, translation pumping, and linger.

The overlay keeps its last content automatically when no events fire (`refresh_panel` only emits on content change), so an idle lock that merely stops OCR keeps the panel visible without new plumbing. Pause (`Pipeline::pause`) and session resets (`region_changed`, called from `settings_changed`, `source_ended`, `shutdown`) already cancel work, clear dialogue, and reset the gate — the idle state must join those reset sites. The per-profile pattern to mirror is the text reveal mode: enum/field in `overglot-settings`, copied by `Profile::from_config`/`apply_to`, mapped onto effective values in `Runtime::pipeline_config()`, edited in the settings UI, split per-profile vs global in the settings controller.

See proposal.md for motivation and the delta specs for the behavior contract.

## Goals / Non-Goals

**Goals:**
- An idle lock inside the pipeline that stops new OCR dispatch (and therefore new recognition/translation) while recognized text stays similar across consecutive passes, keeping the overlay's last state.
- Hysteresis release driven by the graded region-change score, with a minimum idle time.
- Adaptive sampling cadence (active/idle/deep-idle ladder + fast-detection burst) paced in `poll_capture` without touching the capture session.
- Global tuning settings, a per-profile toggle, UI controls, and diagnostics counters, all following existing patterns.

**Non-Goals:**
- Changing the PipeWire session, fps, or `CaptureRequest` lifecycle.
- Locking on empty OCR results (a text-free region never engages the lock).
- Pausing the tick machinery: settling, display, linger, and in-flight translations continue while locked; only new recognition stops.
- Offline OCR scheduling, overlay UX, or OCR-engine CPU capping (proposal out-of-scope list).

## Decisions

### D1: Entry is text-similarity driven; thresholds shape release and cadence

Entry condition: `idle_passes` consecutive OCR passes whose recognized texts are pairwise similar (normalized text similarity ≥ `idle_text_similarity`, reusing the pipeline's existing similarity helper from `pipeline/heuristics.rs`). The streak resets on a dissimilar text or an empty/short result.

The enter threshold (`idle_enter_threshold`) is the change-score level below which a sample counts as *quiet* — it drives the sampling ladder. The unlock threshold (`idle_unlock_threshold`, strictly higher) is the level above which a sample is *real change* — it triggers release. Scores between the two hold the current state (hysteresis band).

- Alternative considered: also requiring `score < enter` for each pass. Rejected: an animated background behind a translucent dialogue box can push the change score above any stillness bound while the text is rock-stable — exactly the proposal's headline use case. Text stability is the robust signal; the change score is not.

### D2: Release latches, then waits out the minimum idle time

A frame whose score exceeds `idle_unlock_threshold` while locked sets an `unlock_pending` latch. The lock releases at the first frame or tick where the latch is set **and** `now - locked_since ≥ idle_min_ms`. On release: reset the pass streak, reset the gate (`gate.reset()`, matching `resume()`/`region_changed()`) so the next frame is forced through OCR, and start a fast-detection burst if the ladder was at deep-idle.

- Alternative considered: requiring the change and the elapsed time at the same sample. Rejected: a new subtitle that appears during the minimum-idle window and then holds still would never produce another above-threshold sample, deadlocking the lock with the new line on screen.

### D3: Lock semantics — stop recognition, not the state machine

While locked, `on_frame` still calls the gate (keeping the signature current) but skips OCR dispatch, records `frames_skipped_idle` with skip reason `"idle-lock"`, and drops any queued frame. Tick machinery, settle confirmation, display, linger, and already-recognized lines' translations continue, so a line recognized just before locking still settles, displays, and translates. In-flight translation requests complete. New translation requests can only originate from new recognition, so translation quiesces naturally.

### D4: Cadence computed in the pipeline, applied in `poll_capture`

The pipeline sees every change score, so it owns the ladder. A new `pipeline/idle.rs` module holds an `IdleController` (lock state, pass streak, quiet streak, ladder level, burst counter) plus an `IdleParams` struct mirroring `PipelineConfig` fields. The gate gains `observe(frame) -> (changed, score)`; `changed()` stays for compatibility. The pipeline exposes `sampling_interval_ms()`, and `poll_capture` paces its `latest()` consumption against it (`next_sample_due`), leaving fps and the session untouched.

Ladder rules (sample = a forwarded frame):
- quiet sample (`score ≤ idle_enter_threshold`): quiet streak + 1; level = Active below `IDLE_AFTER_SAMPLES` (4), Idle below `DEEP_AFTER_SAMPLES` (12), DeepIdle at or above. Transition counts are internal constants; the intervals are the settings.
- real change (`score > idle_unlock_threshold`): streak reset; if the level was DeepIdle, start a burst of `idle_burst_samples` samples at the active interval.
- band (`enter < score ≤ unlock`): streak and level hold.
- burst: interval = active while samples remain; the ladder re-stretches as stillness returns.
- active interval = `1000 / fps`, passed to the pipeline via `PipelineConfig::active_sample_ms` (runtime already owns fps); idle mode off ⇒ interval is always active.

New-subtitle detection latency at DeepIdle is one `idle_deep_sample_ms` (default 4 s); the burst then samples the start of the new dialogue at the active rate. Documented trade-off, accepted by the proposal.

### D5: Configuration surface

Settings-side (`crates/overglot-settings/src/config.rs`), all under the existing `[pipeline]` table with `#[serde(default)]` raw mirrors — no config version bump, old files load unchanged:

| Field | Default | Validation |
|---|---|---|
| `idle_enter_threshold` | `0.02` | 0..1 |
| `idle_unlock_threshold` | `0.10` | 0..1, must exceed enter |
| `idle_text_similarity` | `0.95` | 0..1 |
| `idle_passes` | `3` | 1..=10 |
| `idle_min_ms` | `2000` | 0..=60000 |
| `idle_sample_ms` | `1500` | 200..=10000 |
| `idle_deep_sample_ms` | `4000` | 500..=30000, ≥ idle |
| `idle_burst_samples` | `8` | 1..=64 |

Invalid pairs (unlock ≤ enter, deep < idle) fall back to both defaults with a warning, mirroring the existing invalid-value fallback pattern. The documented-config fixture gains the new keys.

Per-profile toggle: `static_content_idle: bool` in the profile (default off when absent), stored in `DialogueConfig` like `advance_mode`/`text_reveal` so the controller's profile-vs-global split routes it to the active profile; `Profile::from_config`/`apply_to` and the duplicate/rename/persist paths carry it. `Runtime::pipeline_config()` maps it plus the thresholds into the app `PipelineConfig` (new `IdleParams` sub-struct), the same place text reveal becomes effective waits.

### D6: UI placement

- Profiles page (`settings_ui/pages.rs::profiles_page`): a card with a checkbox for the active profile's idle mode and help text explaining that OCR and translation pause while the subtitle content stays static and the last overlay state stays visible. Edits go through the standard `draft.edit_if_changed` debounce-save; `page_for_field` routes `dialogue.static_content_idle` errors to the Profiles page.
- Advanced page: a "static-content idle" card of sliders for the eight global tuning fields, alongside the existing pipeline-timing sliders (pipeline timing lives under Advanced per the overlay-control-presentation rule).
- Labels follow the existing Russian UI strings.

### D7: Diagnostics

Flat counters on `Diagnostics` (state.rs pattern): `idle_lock_enters`, `idle_lock_exits`, `idle_time_ms` (accumulated on exit), `idle_lock_active` (current state), `cadence_transitions`, `fast_bursts`. `last_skip_reason` gains `"idle-lock"`. `Runtime::publish_status()` logs the new fields in its 2-second diagnostics line.

### D8: Reset points

The idle controller resets (lock cleared, streaks zeroed, ladder Active, burst cleared) wherever the gate already resets: `pause()` (pause overrides idle; resume starts clean), `region_changed()` (covers profile switch and settings changes), `source_ended()`, `shutdown()`, and pipeline start. This prevents a stale lock from leaking across sessions.

## Risks / Trade-offs

- [Sustained animation scoring above `idle_unlock_threshold` while locked] → periodic release/re-lock cycling; with defaults this still cuts OCR runs roughly 70% (3 passes per ≥2 s window instead of every 250 ms), the enter/unlock hysteresis absorbs borderline noise, and the `idle_lock_enters`/`idle_lock_exits` counters plus help text ("a higher unlock threshold makes the lock harder to leave") let users tune it.
- [New-subtitle detection waits one deep-idle interval] → accepted by the proposal; the fast-detection burst removes the downstream delay once change is detected.
- [Misconfigured thresholds silence the feature or wedge the lock] → load-time validation falls back to defaults with warnings; pause/resume always clears the lock.
- [OCR similarity misreads keep the streak from accumulating] → safe failure mode: the pipeline behaves exactly as today.
- [Sampling pacing changes frame-forwarding cadence for all profiles] → when idle mode is off the interval equals the active fps period, so behavior matches today's within one 20 ms loop tick.

## Migration Plan

No config version bump: all new fields are `#[serde(default)]` on the raw mirrors, so version-2 configs and profiles load unchanged and missing values take documented defaults. Rollback is reverting the commit; no persisted state changes shape.

## Open Questions

None.
