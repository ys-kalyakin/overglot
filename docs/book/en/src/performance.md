# Performance

These numbers come from the reference machine: Ryzen 7 5700X3D (16 threads),
Fedora 45, KDE Plasma 6.8.3 Wayland, one 2560×1440 output at scale 1. They are
measurements, not guarantees; your CPU, GPU, provider, and scene will differ.

## What affects latency

For a new subtitle line, the delay is roughly:

```text
settle wait (0 for Instant, up to 500 ms for Typewriter)
  + OCR (p95 about 170 ms for Japanese, 64 ms for English)
  + provider time to first streamed token (p95 about 576 ms)
  + overlay render (well under 1 ms)
```

A live observation on 2026-11-26 showed the translated overlay for a new English
line about **2.5–3 seconds** after the line settled. That included the 500 ms
settle window, OCR, and the DeepSeek preset (p50 748 ms, p95 1,297 ms). The line
was translated once and stayed cached while it remained on screen.

With **Instant** text reveal, the settle term disappears. With a typewriter
profile and a zero settle, it also disappears. Streaming lets provisional text
appear earlier than the final translation, but the final result still replaces
it.

## Capture

The production path runs `gst-launch-1.0` and delivers raw RGBA frames to the
app. Synthetic baseline at 4 fps, 12 seconds wall clock:

| Metric | Value |
|---|---:|
| User CPU | 0.14 s |
| System CPU | 0.02 s |
| Share of one core | about 1.3% |
| GStreamer peak RSS | about 40 MB |

The app keeps one RGBA copy per frame in a latest-value slot. With region-only
capture the slot holds the cropped subtitle strip (about 2.4 MB for the default
region at 1440p) instead of the full 14 MB monitor frame. A static screen still
flows through `videorate`, so idle capture has a small constant cost rather than
zero. The live portal session adds compositor capture and PipeWire decode; the
measured live baseline is below.

## Live runtime baseline

Measured on the reference machine with the profiling build, portal capture at
4 fps, PP-OCRv6 with 2 threads, and the `default` profile with adaptive OCR
enabled. Each scenario ran for 30 seconds after a 10-second warmup and was
sampled with `scripts/perf-snapshot.sh`:

| Scenario | App CPU, before → after | Capture CPU, before → after | Total CPU, before → after | Context switches/s, before → after | App RSS, before → after |
|---|---:|---:|---:|---:|---:|
| Paused | 2.00 → 2.00% | 2.59 → 2.53% | 4.59 → 4.52% | 50.3 → 4.1 | 245 → 251 MB |
| Static capture | 2.03 → 2.00% | 2.63 → 2.59% | 4.66 → 4.59% | 50.2 → 4.0 | 245 → 251 MB |
| Active dialogue | 12.97 → 13.51% | 2.56 → 2.56% | 15.53 → 16.07% | 52.2 → 13.0 | 462 → 401 MB |
| Settings open | 2.06 → 2.06% | 2.63 → 2.49% | 4.96 → 4.86% | 50.5 → 4.1 | 385 → 338 MB |

The active dialogue row used a fullscreen 900 ms line-change loop and local
Ollama `translategemma:4b`, so it measures OCR and local inference rather than a
cloud provider. Both builds used a fresh translation cache so provider work was
not hidden by cache hits. Active CPU is inside the observed run-to-run range: a
60 s pair measured 12.50% before and 12.94% after. The settings row also includes
the settings client child (0.27 → 0.30% CPU, 12 threads, 98 → 99 MB, 18.6 →
18.0 context switches/s).

The fixed 20 ms runtime loop woke at 50 Hz even when the idle sampler was at
4000 ms. After the deadline-driven poll, idle context switches fell to about
4/s and active ones to 13/s. Thread counts stayed at 44 for paused and static
capture, 45 for active dialogue, and 45 plus the settings client's 12. The app
and capture CPU stayed flat, the OCR log still showed 28 runs in 30 s with a
1500 ms sample interval, and the capture child still ran at 4 fps.

The provisional target for static capture is at most 1% of one core for the app
and 3% for the app plus the capture child. It is still not met: zero-filling the
capture buffer dominates the remaining static cost (see the static profile
above). The change is accepted because it more than halves the idle
context-switch rate without a CPU or sampling regression.

### DeepSeek provider follow-up

A follow-up run replaced local Ollama with the DeepSeek preset (`deepseek-flash`,
streaming, 5 s timeout) and kept the same 900 ms line-change loop. With an
isolated translation cache, 33 OCR runs and 10 provider requests over 30 s gave
12.41% app CPU, 2.46% capture CPU, 14.87% total CPU and 11.8 context switches/s.
Provider TTFT averaged 492 ms and total request time 668 ms; the client itself
was not a CPU hotspot.

Two scheduling fixes came out of this run:

- When OCR keeps seeing different text, the sampler now stays at
  `idle_sample_ms` (1500 ms) instead of dropping to `deep_sample_ms` (4000 ms).
  That caps added subtitle delay at about 1.5 s instead of 4 s. It costs OCR CPU
  while dialogue keeps changing, and does not affect static screens.
- While only waiting for a provider reply, the runtime polls at 50 ms instead of
  20 ms. Streaming replies still wake the loop; context switches fell from
  16.2/s to 11.8/s in the 1500 ms scenario.

The static frame copy was removed by storing the capture `Vec<u8>` directly in
an `Arc` instead of copying it into an `Arc<[u8]>`. Static app CPU fell from
2.03% to 1.66% and total CPU from 4.66% to 4.22%. Avoiding the remaining
zero-fill would need a pooled buffer or an unsafe read path and is not part of
this change.

### Runtime wake channel

A later change replaced the timeout-based runtime loop with one coalescing wake
channel. Every event source publishes its event first and then wakes the
runtime; the runtime blocks until an event arrives or the nearest real deadline
expires. The fixed 20/50/250 ms poll cadence is gone.

| Scenario | App CPU, before → after | Capture CPU, before → after | Context switches/s, before → after |
|---|---:|---:|---:|
| Paused | 2.00 → 1.53% | 2.53 → 2.46% | 4.1 → 4.7 |
| Static capture | 1.66 → 1.56% | 2.56 → 2.46% | 4.3 → 4.9 |
| Active dialogue | 12.41 → 12.04% | 2.46 → 2.43% | 11.8 → 10.6 |
| Settings open | 2.06 → 1.80% | 2.49 → 2.53% | 4.1 → 5.7 |

The active row includes diagnostic logging; an info-level run measured 11.71%
app CPU and 11.3 context switches/s. The settings child stayed at 0.30% CPU and
17.9 context switches/s.

This is not a CPU optimization. The differences are within run-to-run noise.
Static capture is still dominated by zero-filling the capture buffer, and
active dialogue by OCR inference. The wake channel matters for event latency
and architecture: it removes timeout-based discovery, but frames still arrive
at 4 fps and the sampler still runs at 1500 ms. OCR averaged 112 → 100 ms,
provider TTFT 492 → 504 ms, and total translation 668 → 680 ms; all within
provider noise.

The control round trip stayed at about 49 ms. The control accept loop sleeps
50 ms on `WouldBlock`, so the runtime wake does not set that floor.

Memory and thread counts were not stable between the two runs, so they are not
used as evidence here.

## Adaptive OCR scheduling

Full PP-OCR detect+recognize is expensive: on the reference machine a Japanese
strip costs about 160 ms wall time and 300 ms CPU per pass. The older gate
dispatched OCR on nearly every changed frame, so animated gameplay could keep
both OCR threads busy even when the subtitle text was unchanged. The adaptive
scheduler changes that in four ways:

- Change detection compares the subtitle band (the last recognized blocks plus
  one line-height of margin) rather than the whole region. Background animation
  outside the band no longer triggers OCR.
- A changed band dispatches one OCR pass immediately, so subtitle onset does
  not wait for a settle window. A completion never starts a back-to-back pass;
  at most one pass is in flight.
- After a no-text result, changed frames probe at most once per second; a static
  scene probes nothing. One immediate retry is allowed for a new line in the
  band that just held text. Text results clear the backoff.
- The idle/deep intervals control only OCR probes. Capture keeps the configured
  fps, so subtitle onset is still observed on every forwarded frame.

### Adaptive OCR region

The scheduler decides when OCR runs; the adaptive region decides how much of
the captured strip it reads.

- The frame signature also reports which sampled rows changed since the
  previous frame, merged into vertical ranges.
- Before dispatch, the union of the last recognized subtitle band and the
  changed rows is padded by 24 px, clamped to the captured frame, and grown to
  at least 48 px around its center.
- OCR uses the full frame when there is no previous band, when the region would
  cover more than 60% of the frame height, on the first pass after a reset or
  idle-lock release, and at least once per second during dialogue.
- If a block returned by a cropped pass touches the top or bottom of the region
  within 2 px, the result is discarded and the same frame is recognized again
  on the full frame. A full pass never retries, so the fallback cannot loop.
- Block rectangles are translated back to captured-frame coordinates, so
  focus-band tracking and in-place placement use the same positions as a
  full-frame pass.

The periodic diagnostics log adds `ocr_cropped_runs`, `ocr_full_runs`,
`ocr_crop_edge_retries`, and `ocr_roi_height` to the existing OCR counters. The
fixture corpus keeps the accepted text and block count unchanged when a
text-band crop is recognized instead of the full fixture image.

The source-side `videocrop` before `videoconvert` reduces the capture pipe from
a full 2560×1440 RGBA frame (about 14.7 MB) to the subtitle strip (about 2.4 MB
for the reporting profile). Cutouts are still masked before OCR, and overlay
mapping stays in monitor coordinates.

The reference budgets for the release build, default profile, documented capture
rate and 2 OCR threads are:

| Scenario | Total CPU | App CPU |
|---|---:|---:|
| Paused or static, no text | ≤ 2% | ≤ 1.5% |
| Animated gameplay, no subtitles | ≤ 10% | ≤ 8% |
| Active dialogue | ≤ 10% | ≤ 8% |
| Settings open | settings process ≤ 1% | runtime ≤ 2% |

Subtitle onset p95 should stay at or below 1.2 s. The offline OCR fixture corpus
is the quality gate for the detector side limit (`det_limit_side_len`, default
960). Lower values cut CPU but are adopted only if Japanese and English
accepted text and block coverage stay unchanged.

## OCR

PP-OCRv6 small, 2 threads, 1× upscale (production defaults), after warmup:

| Fixture | p50 | p95 | CPU per pass |
|---|---:|---:|---:|
| Japanese, Morgana | 160.5 ms | 168.8 ms | 303.9 ms |
| Japanese, Jose | 162.1 ms | 170.1 ms | 295.6 ms |
| English, Yongen-Jaya | 48.9 ms | 50.5 ms | 94.5 ms |
| English, Shibuya Central | 61.1 ms | 64.3 ms | 125.4 ms |
| Blank frame | 173.2 ms | 183.4 ms | 279.1 ms |

- 4 threads reduce Japanese wall time to about 126–142 ms at the same total CPU.
- 2× upscale is rejected: no accuracy gain and blank-frame detection rises to
  545 ms.
- OCR runs only after the changed-frame gate reports a change. Identical frames,
  sub-threshold noise, and suppressed typewriter prefixes do not run OCR.
- The defaults fit the 500 ms settle window with room for translation.

See [OCR](ocr.md) for tuning.

## Translation

DeepSeek benchmark on 2026-11-26, 30 requests, context and no-context:

| Metric | Value |
|---|---:|
| p50 | 748 ms |
| p95 | 1,297 ms |
| mean | 882 ms |

Streaming measurement on 2026-11-27, debug build, no context, 5 lines:

| Line | Time to first token | Total |
|---|---:|---:|
| Japanese, Morgana | 453 ms | 823 ms |
| Japanese, Jose | 576 ms | 719 ms |
| Japanese, wait | 445 ms | 638 ms |
| English, Yongen-Jaya | 432 ms | 603 ms |
| English, Shibuya | 409 ms | 591 ms |

TTFT p50 was **445 ms**, p95 **576 ms**; total p50 **638 ms**, p95 **823 ms**.
The first streamed text arrived about 0.2–0.3 s before the final translation in
this sample. The sample is small and uses no context.

A provider's own latency and rate limits dominate here. Local Ollama or Bergamot
can be faster or slower depending on the model and hardware; DeepL, Google, and
Bergamot do not stream.

## Overlay rendering

The overlay has a render-only benchmark that does not need a Wayland session:

```sh
cargo run --release -p overglot-overlay --example overlay-bench
cargo run --release -p overglot-overlay --example overlay-bench -- --full
```

The default mode measures the incremental path; `--full` is the full-redraw
baseline. Reference machine, release build, synthetic Cyrillic streaming text:

| Scale | Slots | Full steady | Incremental steady | Copy |
|---:|---:|---:|---:|---:|
| 1× | 1 | 0.584 ms | 0.216 ms | 0.037 ms |
| 1× | 2 | 0.843 ms | 0.210 ms | 0.056 ms |
| 1× | 5 | 1.548 ms | 0.265 ms | 0.108 ms |
| 2× | 1 | 1.400 ms | 0.453 ms | 0.133 ms |
| 2× | 2 | 3.109 ms | 0.522 ms | 0.203 ms |
| 2× | 5 | 6.098 ms | 0.728 ms | 0.447 ms |

The first update pays the cold shaping and rasterization cost. At 2× with five
slots, the incremental path is about eight times cheaper than a full redraw in
steady state. The production backend copies only dirty slot rectangles when
possible and falls back to a full panel copy otherwise.

## Memory

- One RGBA frame is retained; the latest-value slot never queues frames.
- OCR processes one job at a time.
- The translation pool holds at most `max_in_flight` futures plus bounded queues.
- The region picker keeps up to three shared-memory buffers while open; they are
  released when it closes.
- OCR models are about 31 MB on disk; the inference plan is created once per
  region shape.
- Bergamot `ja→ru` keeps two models resident and used about 1.6 GB RSS on the
  reference machine.

## Reducing load

- Lower **Frames per second** from 4 to 2 or 1.
- Keep OCR threads at 2 for gaming; raise to 4 only with CPU headroom.
- Keep **Adaptive OCR** on for dialogue-heavy games. Turning it off restores
  fixed-cadence OCR and is the high-CPU choice.
- Lower the **Detector side limit** from 960 toward 640 only if small text still
  reads correctly.
- Use a smaller OCR region, excluding HUD elements with cutouts.
- Use a smaller/faster translation model or a local Ollama model.
- Disable streaming if the provider's stream adds overhead; final-only can be
  simpler.

## Measuring again

```sh
# OCR fixtures (release build).
cargo test -p overglot-ocr --release -- --nocapture

# End-to-end with info logs and the tray running.
RUST_LOG=info cargo run --release -p overglot-app

# Overlay render benchmark.
cargo run --release -p overglot-overlay --example overlay-bench
cargo run --release -p overglot-overlay --example overlay-bench -- --full

# Profiling build with line tables and a sampler that separates the capture child.
cargo build --profile profiling -p overglot-app --bin overglot
./scripts/perf-snapshot.sh --name overglot --duration 30

# CPU counters and sampled stacks for the running app (install `perf` first).
perf stat -p <pid> -- sleep 30
perf record -F 99 -g -p <pid> -- sleep 30
perf report
```

`perf-snapshot.sh` samples `/proc` once a second and prints app, `gst-launch-1.0`
capture-child, and aggregate CPU, RSS, threads, and context switches. Use `--pid`
when several processes share the name. The profiling profile inherits release
optimizations and keeps line tables, so `perf report` resolves Overglot functions.
If call graphs are unavailable (`perf_event_paranoid` is 2 or higher), record
without stacks: `perf record -e task-clock:u -F 99 -p <pid> -- sleep 30`.

Inspect capture CPU with `pidstat -p <gst-launch-pid> 1` or `top -H -p <pid>`.
