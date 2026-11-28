# Tasks

## 1. Settings and profile configuration

- [x] 1.1 Add the eight global idle tuning fields with documented defaults and validation fallbacks (enter/unlock pair, text similarity, passes, min idle time, idle/deep sample intervals, burst samples) to the settings `PipelineConfig`, its raw serde mirror, defaults, and clamp/fallback validation; extend `tests/fixtures/config/documented.toml` and the settings tests (`defaults_match_the_design`, `partial_config_keeps_defaults`, `invalid_values_fall_back_and_produce_warnings`) in `crates/overglot-settings/tests/config.rs`; verify with `cargo test -p overglot-settings`.
- [x] 1.2 Add the per-profile `static_content_idle` toggle (default off when absent) to `Profile`, `DialogueConfig`, `from_config`/`apply_to`, and profile parse/serialize; extend the profiles tests for persistence, duplicate/rename, the controller profile-vs-global split, and restart restore in `crates/overglot-settings/tests/profiles.rs`; verify with `cargo test -p overglot-settings`.

## 2. Pipeline idle controller

- [x] 2.1 Extend `FrameGate` in `crates/overglot-app/src/pipeline/gate.rs` with an `observe` method returning the graded change score (fraction of differing samples) alongside the changed verdict, keeping `changed()` behavior; add scoring tests to `crates/overglot-app/tests/frame_gate.rs`; verify with `cargo test -p overglot-app --test frame_gate`.
- [x] 2.2 Create `crates/overglot-app/src/pipeline/idle.rs` with `IdleParams` (mapped config fields incl. active sample interval) and `IdleController` implementing text-similarity entry (`note_ocr_text`), latch-then-min-idle release with hysteresis band (`observe_frame`), ladder levels and fast-detection burst, sampling-interval accessor, and reset; cover entry (stable text, animated frames, mode off, empty text), release (threshold after min idle, latch before min idle, hysteresis band hold), ladder stretch/burst/fixed-cadence, and reset in module unit tests; verify with `cargo test -p overglot-app --lib pipeline::idle`.

## 3. Pipeline integration

- [x] 3.1 Wire `IdleController` into `Pipeline` in `crates/overglot-app/src/pipeline/state.rs`: `IdleParams` on `PipelineConfig` with defaults, idle reset joined to `pause`/`resume`/`region_changed`/`source_ended`/`shutdown`, locked-frame skip with `"idle-lock"` reason and queued-frame drop in `on_frame`, release-triggered gate reset, and tick-driven latch release; add the diagnostics counters (`idle_lock_enters`, `idle_lock_exits`, `idle_time_ms`, `idle_lock_active`, `cadence_transitions`, `fast_bursts`) and verify the reset/lock/diagnostic behavior with tests in `crates/overglot-app/tests/pipeline.rs` mirroring the pause, region-change, and diagnostics templates; verify with `cargo test -p overglot-app --test pipeline`.
- [x] 3.2 Expose the current sampling interval from the pipeline and pace frame forwarding in `Runtime::poll_capture` (`crates/overglot-app/src/runtime/capture.rs`) against it without changing the capture session; add a runtime test that the pacing gates frame delivery by interval and passes frames through at the active rate when idle mode is off; verify with `cargo test -p overglot-app --lib runtime`.

## 4. Runtime and UI plumbing

- [x] 4.1 Map the new settings fields onto `PipelineConfig::IdleParams` and the per-profile toggle in `Runtime::pipeline_config`, and add the idle fields to the `publish_status` diagnostics log in `crates/overglot-app/src/runtime/mod.rs`; extend the runtime unit tests (`pipeline_config_applies_text_reveal_to_settle_waits`, `switching_profiles_applies_the_new_text_reveal_timing` patterns) to cover idle params and profile-switch of the toggle; verify with `cargo test -p overglot-app --lib runtime`.

## 5. Settings UI

- [x] 5.1 Add the per-profile static-content idle toggle card with help text to the Profiles page and route `dialogue.static_content_idle` errors to the Profiles page in `crates/overglot-app/src/settings_ui/`; extend the settings-UI field-routing tests; verify with `cargo test -p overglot-app --lib settings_ui`.
- [x] 5.2 Add the global idle tuning sliders card to the Advanced page in `crates/overglot-app/src/settings_ui/pages.rs` with Russian labels and help text, editable through the standard draft debounce-save; verify the page renders and edits persist through the controller with a settings-UI test; verify with `cargo test -p overglot-app --lib settings_ui`.
- [x] 5.3 Document the idle lock and adaptive cadence behavior in `docs/pipeline.md` and verify the documented defaults match the settings implementation.

## 6. Full verification

- [x] 6.1 Run the complete workspace check: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo fmt --check`; fix any fallout and confirm all suites pass.
