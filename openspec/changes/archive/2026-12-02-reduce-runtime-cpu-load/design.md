# Design

## Context

See `proposal.md` for the measured problem. The current pipeline has three properties that combine badly:

- `FrameGate` compares about 8,192 luminance samples across the whole subtitle region with a 0.2% tolerance. Background animation inside the region therefore passes the gate on most frames.
- `PipelineState::on_frame` dispatches OCR immediately on a changed frame, keeps one queued frame while OCR is busy, and `on_ocr_result` re-dispatches that queued frame immediately. OCR can run back-to-back at engine speed.
- `IdleController` locks only after several similar OCR results, never locks on no text, and its idle ladder slows the *capture* sampling interval to 1.5–4 s. The per-profile toggle defaults to off.

Capture currently converts the full monitor to 2560×1440 RGBA at the configured rate, then the app crops the subtitle region and masks cutouts. The settings window requests a repaint every 500 ms while controls are enabled.

## Goals / Non-Goals

**Goals:**

- Make the default release path approach the CPU budgets in `specs/runtime-performance/spec.md`.
- Preserve or improve subtitle onset latency, with a p95 target of 1.2 s.
- Keep the existing OCR models, languages, cutout semantics, and coordinate mapping.
- Keep capture at the configured frame rate, including while OCR is locked.
- Keep all tuning observable and reproducible with the existing measurement script.

**Non-Goals:**

- GPU inference, a new OCR model, or incremental detection reuse. `pure-onnx-ocr` exposes no API for reusing detector output.
- Changing translation providers or overlay rendering.
- Lowering the configured capture rate, downscaling frames before OCR, or changing the OCR language set.
- Adding a general-purpose scene-change detector. The focus is subtitle text.
- Replacing the portal permission model or the capture lifecycle.

## Decisions

### 1. Schedule OCR on a subtitle-band change, not on every changed frame

The pipeline will keep the cheap gate at the capture cadence but add a small recognition scheduler:

- `FrameSignature` records its sample step and samples-per-row so it can compare a horizontal band without resampling. A band comparison uses the existing samples whose `y` falls inside the band and falls back to the whole region when the band contains too few samples.
- `FrameGate` gains an observation that returns both the whole-region score and the focus-band score. The focus band is derived from the last recognized blocks: the union of their rectangles expanded by one line height (minimum 24 px), clamped to the frame. When no blocks exist, the whole region is the band.
- The gate tolerance rises from 0.002 to 0.005 so low-level compression noise inside the band does not trigger work. The idle enter/unlock thresholds become 0.01/0.02, which a new text line exceeds but a static glyph does not.
- A changed band dispatches OCR immediately, so subtitle onset is not delayed by a settle window. While OCR is busy, only a `dispatch_due` flag is retained; the next captured frame supplies fresh pixels.
- While no text is known, a changed frame may be dispatched at most once per `NO_TEXT_PROBE_MS` (1,000 ms). A truly static scene produces no probe at all, because the gate is unchanged. A no-text result keeps the last band and arms one immediate retry for a new line in that band; the retry is consumed once, so repeated no-text results cannot defeat the backoff.
- While text is locked and the band score is zero, no probe runs. If the band has sub-threshold motion, the idle/deep probe interval applies as a safety net for slow fades. This keeps a static screen at effectively zero OCR.
- OCR keeps one run in flight. While busy, newer frames are dropped and only a `dispatch_due` flag is retained; the next frame after completion supplies fresh pixels. The immediate re-dispatch in `on_ocr_result` is removed. This is the direct fix for the 919 back-to-back runs.

Alternatives considered: lowering the capture rate (rejected: onset latency), enabling the old idle mode alone (rejected: the 10% unlock threshold misses new lines on a wide strip and the ladder slows capture), and comparing recognized text after OCR (rejected: the OCR cost is already paid).

### 2. Keep capture cadence independent of the OCR probe interval

`IdleController::sampling_interval_ms` currently paces the capture reader. It will become an OCR probe interval. The runtime will always use the active capture interval for `next_sample_due_ms`, and the pipeline will decide whether the current frame needs OCR. The idle ladder therefore changes how often OCR probes stable text, never how often frames are forwarded.

Consequences:

- A subtitle appearing after a long lock is observed on the next captured frame, not after 4 s.
- The capture child and frame reader keep a constant, predictable rate.
- The existing `Idle runtime wakeup` and `Deadline-driven wake timeout` requirements remain satisfied because capture deadlines are unchanged.

The lock release check gains a settle condition: a band change latches `unlock_pending`, but release waits until the band is quiet again and `min_idle_ms` (250 ms) has passed. This gives a new line one frame to finish appearing instead of unlocking on a partial frame.

### 3. Source-crop the capture pipeline to the subtitle region

Introduce a pixel crop computed from the configured normalized region and the portal stream size, using the same rounding as `crop::crop_region`. The GStreamer pipeline becomes:

```text
pipewiresrc ... ! videocrop left=L right=W-R top=T bottom=H-B
  ! videorate ! video/x-raw,framerate=N/1
  ! videoconvert ! video/x-raw,format=RGBA,width=CROP_W,height=CROP_H
  ! fdsink sync=false
```

- `CaptureInfo` gains the frame origin and size (or a `PixelCrop`) while keeping the full stream width and height for mapping.
- `FrameSpawner::spawn` receives the crop geometry so `GstSpawner` can build the pipeline and `RawFrameProcess` can read crop-sized frames.
- `read_frames` allocates `CROP_W * CROP_H * 4` bytes instead of the full monitor.
- The runtime prepares each frame with `mask_cutouts` when its dimensions match the reported crop; the existing full-frame `crop_region` path remains for a capture source that reports no crop. Cutouts are still computed from the full stream geometry and then translated by the crop origin, so masking is identical.
- A confirmed region change while capture is active stops and restarts the session with the stored grant. The overlay stays hidden until the new stream delivers a frame, avoiding coordinates from the old crop.

Alternatives considered: downscaling at capture (rejected: small subtitle text loses recognition quality), keeping the full-monitor pipe and optimizing only the app copy (rejected: the conversion and 14.7 MB/frame pipe dominate idle capture), and cropping after `videoconvert` (rejected: it saves the copy but not the conversion).

### 4. Reduce OCR per-pass cost without changing the model

- Add `det_limit_side_len` to the OCR configuration and pass it to `OcrEngineBuilder::det_limit_side_len`. Default 960. Benchmark 736 and 640 on every Japanese and English fixture; adopt a lower default only when accepted text and block coverage are unchanged.
- Replace the RGBA→RGB path that currently copies into an RGBA image, then converts into a second RGB image with a single direct conversion loop.
- Keep `inference_threads = 2`. Four threads reduce wall time but not total CPU and are not the problem here.
- Do not add 2× upscale or a second detector pass.

### 5. Make the settings window event-driven

The status and capture pollers already update shared state from another thread. Pass an `egui::Context` clone (or a small repaint callback) to each poller and call `request_repaint()` when it publishes an update. Remove the unconditional 500 ms `request_repaint_after` at `settings_ui/mod.rs` ~2071. Keep the 50/100/150 ms repaints only while a picker, positioner, model operation, or invalid draft is active.

This targets the separate settings process, which was observed at about 5.4% CPU while idle in the debug build and contributes to the reported 10% idle figure.

### 6. Diagnostics and evidence

Add these release-build diagnostics:

- `ocr_dispatched`, `ocr_skipped_stable`, `ocr_skipped_no_text`, `ocr_deferred_busy`.
- `ocr_interval_avg_ms` and `ocr_interval_p95_ms` from a 64-entry ring buffer of dispatch intervals.
- `ocr_mode` (`active`, `settling`, `locked`, `no-text-backoff`) and the active focus-band height.
- Existing per-stage totals and frame skip counters remain.

The periodic log reports the new fields next to the existing OCR averages. The measurement plan uses `scripts/perf-snapshot.sh` with a 10 s warmup and 30 s samples, reporting the app, the `gst-launch-1.0` child, and the aggregate. The published 4 fps baseline remains the continuity reference; the reporting user's 5 fps profile is recorded as a separate before/after row.

### 7. Defaults and compatibility

- `DialogueConfig::static_content_idle` and `Profile::static_content_idle` default to `true` for new and unset profiles.
- Existing profiles that explicitly contain `static_content_idle = false` keep that value. The Profiles page labels the off state as the high-CPU choice and points at the toggle. No silent migration overwrites an explicit user setting.
- `idle_enter_threshold = 0.01`, `idle_unlock_threshold = 0.02`, `idle_min_idle_ms = 250`, `idle_deep_sample_ms = 6000`, `idle_passes = 3`, `idle_burst_samples = 8`.
- `ocr.det_limit_side_len = 960`, supported range 480–1,280.
- No config schema bump is required for these fields. Tests that assert the old defaults must be updated.

## Risks / Trade-offs

- **A subtitle that jumps far outside the previous text band waits for the probe.** → The band includes one line height of margin; when the region is short (at most four line heights) the whole region is used; the deep probe remains a safety net. The settings help explains the trade-off.
- **A lower detector limit can lose small text.** → The limit is adopted only after the full Japanese and English fixture corpus keeps accepted text and block coverage; invalid values are rejected.
- **Removing the immediate re-dispatch can add up to one capture interval of latency after a slow OCR pass.** → The next capture frame is at most 250 ms away at 4 fps, and the p95 onset budget is 1.2 s.
- **Source-side crop changes color-conversion edge pixels and adds a GStreamer element.** → The crop geometry is tested against the full-frame path; a missing `videocrop` is reported as a capture start error; a live smoke test runs before release.
- **Region changes now restart capture.** → The stored grant should restore silently; the overlay stays hidden until the new stream is ready, so no stale coordinates are shown.
- **Users with an explicit `static_content_idle = false`, including the reporting profile, do not get the full benefit until they toggle it on.** → The UI labels the off state as high CPU and the performance page shows the expected difference; the toggle is one click and applies live.
- **Event-driven settings repainting can miss an update if a poller does not wake the UI.** → Each poller gets the context and is tested by changing capture state while the window is open; the 50/100/150 ms paths still cover pending operations.

## Migration Plan

1. Land the scheduler and pipeline changes behind the existing `static_content_idle` toggle; measure with the toggle on and off.
2. Land source-side crop with the full-frame crop path retained as the fallback for sources that do not report a crop.
3. Change defaults only after the before/after measurements pass the OCR fixture quality gate.
4. Publish both language editions of the performance guide, including the new animated-gameplay scenario and the high-CPU meaning of the off toggle.
5. Rollback is per-component: disable adaptive scheduling with the existing toggle, and revert the crop pipeline independently if GStreamer negotiation fails. No data migration is required.
