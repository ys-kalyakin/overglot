# Tasks

## 1. Capture the before baseline

- [ ] 1.1 Define a reproducible animated-gameplay-without-subtitles scene (the reporting GTA LCS route or a recorded 30 s clip) and document how to replay it. Verify the same scene is used for every before and after run.
- [ ] 1.2 Record the current release baseline for paused, static, animated no-text, active dialogue, and settings open at the documented 4 fps reference settings and at the reporting 5 fps profile. Use `./scripts/perf-snapshot.sh --name overglot --duration 30` after a 10 s warmup and save the raw output under `/tmp/opencode/overglot-cpu-before/`. Verify each scenario has separate app, capture-child, and aggregate CPU rows plus the OCR run count.
- [ ] 1.3 Record the current OCR fixture baseline with `cargo test -p overglot-ocr --release -- --nocapture`. Save the recognized text and block coverage for every Japanese and English fixture under `/tmp/opencode/ocr-before/` and verify every fixture is represented.

## 2. Change gate and subtitle band

- [x] 2.1 Extend `FrameSignature` in `crates/overglot-app/src/pipeline/gate.rs` with its sample step and samples-per-row, and add `change_fraction_in_band` that compares only sampled rows inside a band. Add unit tests for a band score, an empty-band fallback, and a dimension mismatch.
- [x] 2.2 Derive a focus band from the last recognized block rectangles in `crates/overglot-app/src/pipeline/state.rs`: union the blocks, add one line-height of margin (minimum 24 px), clamp to the frame, and use the whole region when no blocks exist or the region is at most four line heights. Add tests for one line, two lines, no blocks, and a block at the frame edge.
- [x] 2.3 Observe both the whole-region and focus-band scores in `FrameGate`, raise the gate tolerance from 0.002 to 0.005, and reset the band on region change, pause/resume reset, and source end. Add a test where background motion outside the band is ignored and a new line inside the band is detected.
- [x] 2.4 Update the idle defaults in `crates/overglot-settings/src/config.rs` and `crates/overglot-settings/src/profile.rs`: adaptive OCR on by default, enter 0.01, unlock 0.02, minimum idle 250 ms, deep probe 6000 ms. Update every test that asserts the old defaults and verify an explicit `false` still deserializes as off.

## 3. Adaptive OCR scheduling

- [x] 3.1 Dispatch OCR on the first changed frame without a settle wait, including the first frame after start/reset and after an in-flight pass. Add tests for immediate dispatch and for a newer change arriving while OCR is busy.
- [x] 3.2 Remove the immediate queued-frame re-dispatch in `on_ocr_result`, keep at most one OCR run in flight, and retain only a `dispatch_due` flag while busy. Add tests that a completion does not start a back-to-back pass and that the next captured frame supplies fresh pixels.
- [x] 3.3 Add no-text backoff: after a no-text result, a changed frame may dispatch at most once per 1,000 ms, and a static unchanged scene dispatches nothing. Keep the last band and allow one immediate retry for a new line in that band during the backoff. Add tests for the probe deadline, the same-band retry, a static no-text scene, and a text result clearing the backoff.
- [x] 3.4 Separate capture cadence from OCR probes: rename the idle-controller interval to an OCR probe interval, keep `next_sample_due_ms` at the active capture interval in `crates/overglot-app/src/runtime/capture.rs`, and update `crates/overglot-app/src/runtime/mod.rs` plumbing. Add tests that the capture deadline stays constant while the OCR interval changes.
- [x] 3.5 Require a quiet band and the 250 ms minimum idle before releasing the stable-text lock, then dispatch the current frame. Add tests for a new line inside the band, a new line during a partial reveal, and background motion outside the band.
- [x] 3.6 Add release diagnostics for dispatched, stable-skipped, no-text-skipped, and busy-deferred OCR passes, the current scheduling mode, and a 64-entry dispatch-interval ring with average and p95. Verify a release run’s periodic log prints every new field.

## 4. Settings defaults and labels

- [x] 4.1 Update the Profiles page toggle in `crates/overglot-app/src/settings_ui/pages.rs` to the adaptive OCR wording, show the on-by-default state, and label the off state as the high-CPU choice. Verify the help text names the 2% static budget and the fixed-cadence consequence.
- [x] 4.2 Update the Advanced tuning controls so their intervals are labelled OCR probe intervals and the help says capture rate is unchanged. Add a settings test or manual check that changing the deep interval leaves the capture rate at the configured fps.

## 5. Settings window idle CPU

- [x] 5.1 Pass an `egui::Context` clone or repaint callback to the status and capture-grant pollers in `crates/overglot-app/src/settings_ui/mod.rs`, call `request_repaint()` when they publish an update, and remove the unconditional 500 ms repaint at ~line 2071. Keep the 50/100/150 ms paths for pending operations.
- [ ] 5.2 Open the settings window, leave it idle for 30 seconds, and measure its process with `scripts/perf-snapshot.sh --pid <settings-pid> --duration 30`. Verify at most 1% CPU and that a capture status change still refreshes the page.

## 6. Region-only capture

- [x] 6.1 Add a pixel crop geometry computed from the normalized region and stream size using the same rounding as `crop_region`, and extend `CaptureInfo` with the frame origin and size while keeping the full stream dimensions. Add tests that the crop matches the full-frame crop for fractional, clamped, and invalid regions.
- [x] 6.2 Add `videocrop` before `videorate` and `videoconvert` in `crates/overglot-capture/src/portal.rs`, pass the crop geometry through `FrameSpawner::spawn`, and make `RawFrameProcess`/`read_frames` read crop-sized frames. Add a test that asserts the `left/right/top/bottom` arguments and the frame buffer size.
- [x] 6.3 Update `crates/overglot-app/src/runtime/capture.rs` to mask cutouts directly on a pre-cropped frame and keep the full-frame `crop_region` path as a fallback when the source reports no crop. Add an equivalence test for cutout pixels and frame dimensions.
- [x] 6.4 Restart capture when the confirmed region changes while capture is active, using the stored grant, and keep the overlay hidden until the new stream delivers a frame. Verify with the on-screen picker that frames use the new dimensions and the overlay stays aligned.
- [ ] 6.5 Smoke-test the new pipeline on the reporting machine with `gst-inspect-1.0 videocrop` and a live portal capture. Verify capture starts, frames arrive, and cutouts remain transparent before OCR.

## 7. OCR per-pass cost

- [x] 7.1 Add `det_limit_side_len` to `OcrConfig`, `PpOcrV6Config`, and `crates/overglot-ocr/src/engine.rs`, pass it to `OcrEngineBuilder::det_limit_side_len`, validate the 480–1,280 range, and add a propagation test.
- [ ] 7.2 Benchmark 960, 736, and 640 on every OCR fixture with `cargo test -p overglot-ocr --release -- --nocapture` and compare against the task 1.3 baseline. Adopt the lowest value that keeps accepted text and block coverage, otherwise keep 960.
- [x] 7.3 Replace the RGBA-to-RGB preprocess copy chain in `crates/overglot-ocr/src/engine.rs` with one direct conversion loop. Add a test that the new RGB buffer equals the old conversion on fixture frames.
- [x] 7.4 Add the detector limit control to the Advanced settings page with the documented range, inline validation, live apply, and the CPU/quality warning. Verify an invalid value leaves the saved value unchanged.

## 8. Evidence and documentation

- [ ] 8.1 Re-run every scenario from task 1.2 with the release build and adaptive OCR on, at the same 4 fps reference and 5 fps reporting settings, saving output under `/tmp/opencode/overglot-cpu-after/`. Verify the runtime-performance budgets: static total ≤2%, animated no-text and active dialogue total ≤10% with app ≤8%, settings ≤1% and runtime ≤2%.
- [ ] 8.2 Re-run the OCR fixture check and verify every Japanese and English fixture keeps its task 1.3 accepted text and block coverage. Record the chosen detector limit and the before/after OCR timing.
- [ ] 8.3 Update `docs/book/en/src/performance.md` and `docs/book/ru/src/performance.md` together with the before/after tables, the new animated-gameplay-without-subtitles scenario, adaptive OCR behavior, source-side crop, detector limit, settings idle repaint, and the high-CPU meaning of the off toggle.
- [x] 8.4 Check `README.md` and `README.ru.md` for recommended default, fps, or idle-mode text that this change makes stale; update both editions only if needed.
- [x] 8.5 Run `scripts/check-docs-parity.sh` and `scripts/build-docs.sh` and verify both pass.
- [x] 8.6 Run `cargo fmt --all --check`, `cargo check --workspace`, and `cargo test --workspace` and verify all pass.
- [ ] 8.7 Manual acceptance run: capture a game, confirm cutouts, change the region with the picker, let a subtitle appear after a long lock, play animated no-text gameplay, open and idle the settings window, and pause/resume. Verify overlay alignment, subtitle onset, and the measured budgets.
- [x] 8.8 Run `openspec validate reduce-runtime-cpu-load --strict` and verify it passes.

## Workflow follow-up

- Archive the change after review and after the performance guide numbers are published.
