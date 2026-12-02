# Proposal

## Why

The release build still burns about **48% of one core** during animated gameplay because the pipeline runs full PP-OCR detection and recognition on roughly 82% of captured frames even when the recognized text has not changed: 919 OCR runs in 110 seconds at 61 ms each, while the static-content lock never engages. Debug builds amplify the same work to about 154%, but the release cost alone is unacceptable, and the documented active-dialogue baseline depends on a non-default idle mode. On a wide 2418×245 subtitle strip the existing unlock threshold (10% of the region) can also miss a new subtitle line (2–4% of pixels), so simply turning idle on risks leaving stale text on screen.

## What Changes

- **Make adaptive OCR the default.** Observe every captured frame through the cheap change gate, but dispatch OCR only when the subtitle area actually changes. Lock OCR after stable recognized text, back off to about 1 Hz while no text is present, and enforce at most one OCR run per configured interval. A stale queued frame is dropped instead of being re-dispatched immediately.
- **Focus change detection on the subtitle band.** Derive a horizontal band from the last recognized blocks plus one line-height of margin. Background animation outside that band no longer triggers OCR, and a new line in a wide strip releases the lock reliably.
- **Decouple capture cadence from OCR cadence.** Keep forwarding frames at the configured capture rate so a subtitle appearing during deep idle is noticed within one frame instead of after a 1.5–4 s sampling gap. The idle ladder controls OCR probes, not capture responsiveness.
- **Capture only the selected region.** Add a `videocrop` stage before `videoconvert` in the GStreamer pipeline and report the resulting frame size. The full 2560×1440 RGBA pipe drops from about 14.7 MB to about 2.4 MB per frame; cutout masking, frame-local OCR geometry, and coordinate mapping keep their current behavior. A region change while capturing restarts the capture session.
- **Reduce per-pass OCR cost.** Expose the detector input limit (default 960) and benchmark 736 and 640 against the existing Japanese and English fixtures. Lower the default only if recognition accuracy holds. Remove redundant RGBA-to-RGB copies from preprocessing and keep inference at two threads.
- **Stop idle settings repaints.** Replace the unconditional 500 ms settings-window refresh with event-driven updates, or a slow poll only while a status request is pending.
- **Publish evidence and budgets.** Add an “animated gameplay without subtitles” reference scenario, record before/after numbers for every scenario including the capture child, and define release CPU budgets and diagnostics for OCR skips, lock reasons, and dispatch intervals.
- **BREAKING (behavioral, config-compatible):** the per-profile static-content idle toggle now defaults to on. Existing profiles that explicitly set it to `false` keep the old fixed-cadence behavior and are labelled as the high-CPU choice.

## Capabilities

### New Capabilities

None. The work changes existing runtime, capture, OCR, and settings behavior.

### Modified Capabilities

- `runtime-performance`: add CPU budgets and the animated-gameplay-without-subtitles scenario; require before/after evidence for the default adaptive cadence and diagnostics for OCR skips and dispatch intervals.
- `screen-capture`: capture only the configured subtitle region at the source, report region-sized frames, restart capture on region change, and decouple frame delivery from OCR cadence.
- `subtitle-ocr`: add adaptive recognition scheduling, subtitle-band change focus, stable-text lock, no-text backoff, bounded OCR dispatch, and the detector input limit. Recognition still must not block capture.
- `app-settings`: change the static-content idle default and semantics, expose the detector input limit, and require an idle settings window to stop continuous repainting.

## Impact

- Pipeline: `crates/overglot-app/src/pipeline/{state.rs,gate.rs,idle.rs}`, `crates/overglot-app/src/runtime/{mod.rs,capture.rs,services.rs}`.
- Capture: `crates/overglot-capture/src/{portal.rs,gst.rs,crop.rs,latest.rs}`, `crates/overglot-core/src/capture.rs` (`CaptureInfo`, frame dimensions).
- OCR: `crates/overglot-ocr/src/engine.rs`, OCR configuration plumbing in `crates/overglot-app/src/runtime/services.rs`.
- Settings: `crates/overglot-settings/src/{config.rs,profile.rs}`, `crates/overglot-app/src/settings_ui/{mod.rs,pages.rs}`.
- Tests and fixtures: pipeline timing tests, capture pipeline/crop tests, OCR fixture benchmarks, settings default tests.
- Docs: `docs/book/en/src/performance.md` and `docs/book/ru/src/performance.md`; `README.md` and `README.ru.md` only if the recommended defaults text changes.
- No new dependencies and no changes to the portal permission model, overlay renderer, translation providers, or OCR model files.
