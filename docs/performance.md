# Performance

Reference machine: Ryzen 7 5700X3D (16 threads), Fedora 45, KDE Plasma 6.8.3
Wayland, single 2560x1440 output at scale 1.

## Capture

The production path is `gst-launch-1.0` feeding raw RGBA frames to the app.
Synthetic baseline (GStreamer 1.28.9, `videotestsrc -> videorate 4/1 ->
videoconvert RGBA -> fdsink`, 12 s wall clock):

| Metric | Value |
|---|---:|
| User CPU | 0.14 s |
| System CPU | 0.02 s |
| CPU share of one core | ~1.3% |
| GStreamer peak RSS | ~40 MB |

The app adds one RGBA copy per frame and keeps at most one frame in the latest
slot. At 1440p that is about 14 MB per copy, four times per second when the
screen changes. A static screen still flows through `videorate`; idle capture
therefore has a small constant cost rather than zero.

The live portal session adds compositor capture and PipeWire decode. The live
idle/active numbers are recorded in the end-to-end verification notes (task
9.1) and should replace this baseline once measured.

## OCR

PP-OCRv6 small, 2 threads, 1x upscale (production defaults), after warmup:

| Fixture | p50 ms | p95 ms | CPU ms/pass |
|---|---:|---:|---:|
| Japanese, Morgana | 160.5 | 168.8 | 303.9 |
| Japanese, Jose | 162.1 | 170.1 | 295.6 |
| English, Yongen-Jaya | 48.9 | 50.5 | 94.5 |
| English, Shibuya Central | 61.1 | 64.3 | 125.4 |
| Blank frame | 173.2 | 183.4 | 279.1 |

4 threads reduce Japanese wall time to about 126–142 ms at the same total CPU.
2x upscale is rejected: no accuracy gain and blank-frame detection rises to
545 ms. Full logs and interpretation are in [ocr.md](ocr.md).

OCR runs only after the changed-frame gate reports a change. Identical frames,
sub-threshold noise, and suppressed typewriter prefixes do not run OCR.

## Pipeline

- Sampling: 4 fps by default (1–10 configurable), driven by `videorate`.
- Settle: the active profile's `text_reveal` mode selects the effective waits.
  `typewriter` profiles use 500 ms for a new line and 1000 ms for a growing
  line unless it ends with sentence punctuation. `instant` profiles use 0 for
  both. The global values remain configurable and can be zeroed for typewriter
  profiles; the mode itself is per profile.
- One OCR job at a time; up to `translation.max_in_flight` (default 3)
  translation requests run concurrently. A line change does not cancel an
  older request; growth cancels only that line's obsolete revision.
- Recognized lines are queued in order. In auto mode each translation stays
  visible for at least `dialogue.min_visible_ms` (default 1000 ms), so the
  panel can lag rather than lose a line. The display queue is bounded by
  `dialogue.max_pending_lines` (default 12).
- Late results fill their reserved slots and are cached; lexical caching avoids
  repeated translation of the same line under the same context.

The per-subtitle latency budget is:

```text
settle (0 for an instant profile, up to 500 ms for a typewriter profile) + OCR p95 (~170 ms for Japanese)
  + first streamed token / full response (p95 1.3 s) + overlay render
```

With streaming enabled, the first provisional text can appear after the
provider's time-to-first-token; the final cleaned translation follows when the
stream completes. The final result still replaces the partial, so the perceived
first text is earlier without changing the final quality. In an instant profile
the settle term disappears; a typewriter profile configured with a zero settle
also removes it.

With a translation burst, the first line starts immediately and later lines
start as request slots free up. The panel shows placeholders in recognition
order while the queue drains. No live queue-depth, time-to-display, or
concurrent-request measurement has been recorded for the scheduler yet; it
remains a live-validation item.

The OpenAI-compatible client uses the configured
`translation.openai.timeout_ms` (default 5 s), non-thinking mode for the
DeepSeek preset, and a warm TLS connection. The same timeout bounds the wait for
first stream content and every gap between chunks; there is no separate
two-second cap. An OpenAI-compatible stream is complete only after `[DONE]` or
a final `finish_reason` of `stop`; an Ollama stream is complete after
`done: true`. Other terminal reasons are failures. Mock-server tests cover
timeout, 429, 5xx, malformed stream, empty stream, truncated stream, and
retries.

Live observation (2026-11-26, DP-1 2560x1440 @ 4 fps, 2 OCR threads): the
translated overlay for a new English line appeared roughly 2.5-3 s after the
line settled, including the 500 ms settle window, OCR, and the DeepSeek preset
(p50 748 ms, p95 1,297 ms in `docs/spikes/deepseek.md`). The line was translated
once and stayed cached while it remained on screen.

Streaming measurement (2026-11-27, same machine, debug build, DeepSeek preset,
no context, 5 lines, `real_openai_stream`):

| line | TTFT ms | total ms | deltas | chars |
|---|---:|---:|---:|---:|
| ja_morgana | 453 | 823 | 35 | 100 |
| ja_jose | 576 | 719 | 18 | 59 |
| ja_wait | 445 | 638 | 13 | 38 |
| en_yongen | 432 | 603 | 12 | 21 |
| en_shibuya | 409 | 591 | 9 | 23 |

TTFT p50 **445 ms**, p95 **576 ms**; total p50 **638 ms**, p95 **823 ms**. The
first streamed text therefore arrives roughly 0.2-0.3 s before the final
translation in this sample, and noticeably earlier than the old non-streaming
p50. The sample is small and uses no context; rerun the ignored test for a
larger comparison.

Idle live CPU was not recorded because DP-1 repeatedly dropped off the DRM bus
during verification (`/sys/class/drm/card1-DP-1/status` alternated between
`connected` and `disconnected`). The synthetic capture baseline above (about
1.3% of one core at 4 fps) remains the reference; repeat the live measurement
after the monitor link is stable.

## Overlay rendering

The overlay has a render-only benchmark that does not need a Wayland session:

```sh
cargo run --release -p overglot-overlay --example overlay-bench
cargo run --release -p overglot-overlay --example overlay-bench -- --full
```

The default mode reuses `PanelScratch` and measures the incremental path (dirty
slots only). `--full` uses a fresh scratch for every update as the full-redraw
baseline. Each mode runs 20 streamed-text updates after a warmup and reports
the first update, the steady-state average, and a full-panel copy.

Reference machine, release build, synthetic Cyrillic streaming text, one run:

| Scale | Slots | Full steady ms | Incremental steady ms | Copy ms |
|---:|---:|---:|---:|---:|
| 1x | 1 | 0.584 | 0.216 | 0.037 |
| 1x | 2 | 0.843 | 0.210 | 0.056 |
| 1x | 5 | 1.548 | 0.265 | 0.108 |
| 2x | 1 | 1.400 | 0.453 | 0.133 |
| 2x | 2 | 3.109 | 0.522 | 0.203 |
| 2x | 5 | 6.098 | 0.728 | 0.447 |

The first update pays the cold shaping and rasterization cost (0.46-6.64 ms in
the full runs; 0.49-6.51 ms in the incremental runs). At 2x and five slots the
incremental path is about eight times cheaper than a full redraw in steady
state. The benchmark copies the whole panel; the production backend copies only
the dirty slot rectangles when the writable buffer holds the immediately
previous content version, and falls back to a full panel copy otherwise.

These are synthetic render numbers. Live overlay latency, compositor commit
timing, and idle CPU are still recorded by the manual KDE check; the earlier
end-to-end measurement in this document remains the reference for the full
capture-to-text path.

## Memory

- The latest-frame slot retains at most one RGBA frame.
- The frame gate samples ~8k points and does not retain frames.
- The OCR worker processes one job at a time; the translation pool holds at
  most `max_in_flight` futures plus the bounded display/translation queues. A
  grown line aborts only its own obsolete request.
- The fullscreen picker keeps up to three shared-memory buffers for the
  current output size while it is open; they are released when it closes.
- OCR models are about 31 MB on disk; the in-memory tract plan is created once
  per region shape.

## Measuring again

```sh
# OCR fixtures (release build; see the OCR crate tests).
cargo test -p overglot-ocr --release -- --nocapture

# End-to-end with RUST_LOG=info and the tray running.
RUST_LOG=info cargo run --release -p overglot-app

# Overlay render benchmark (incremental and full baseline).
cargo run --release -p overglot-overlay --example overlay-bench
cargo run --release -p overglot-overlay --example overlay-bench -- --full
```

Capture CPU can be inspected with `pidstat -p <gst-launch-pid> 1` or
`top -H -p <pid>`. Record the live portal numbers here after the first granted
session.
