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
- Settle: 500 ms for a new line; 1000 ms for a growing typewriter line unless
  it ends with sentence punctuation.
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
settle (500 ms) + OCR p95 (~170 ms for Japanese)
  + translation p95 (1.3 s) + overlay render
```

With a translation burst, the first line starts immediately and later lines
start as request slots free up. The panel shows placeholders in recognition
order while the queue drains. No live queue-depth, time-to-display, or
concurrent-request measurement has been recorded for the new scheduler yet;
task 7.3 of `add-dialogue-continuity` covers it.

The DeepSeek client uses a 5 s timeout, non-thinking mode, and a warm TLS
connection. Mock-server tests cover timeout, 429, 5xx, and retries.

Live observation (2026-11-26, DP-1 2560x1440 @ 4 fps, 2 OCR threads): the
translated overlay for a new English line appeared roughly 2.5-3 s after the
line settled, including the 500 ms settle window, OCR, and DeepSeek (p50
748 ms, p95 1,297 ms in `docs/spikes/deepseek.md`). The line was translated
once and stayed cached while it remained on screen.

Idle live CPU was not recorded because DP-1 repeatedly dropped off the DRM bus
during verification (`/sys/class/drm/card1-DP-1/status` alternated between
`connected` and `disconnected`). The synthetic capture baseline above (about
1.3% of one core at 4 fps) remains the reference; repeat the live measurement
after the monitor link is stable.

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
```

Capture CPU can be inspected with `pidstat -p <gst-launch-pid> 1` or
`top -H -p <pid>`. Record the live portal numbers here after the first granted
session.
