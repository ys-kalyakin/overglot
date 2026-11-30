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

The app keeps one RGBA copy per frame in a latest-value slot, about 14 MB at
1440p. A static screen still flows through `videorate`, so idle capture has a
small constant cost rather than zero. The live portal session adds compositor
capture and PipeWire decode; a live idle measurement is still pending.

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
- Enable **Static-content idle** for dialogue-heavy games.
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
```

Inspect capture CPU with `pidstat -p <gst-launch-pid> 1` or `top -H -p <pid>`.
Live portal idle/active numbers still need to be recorded on a stable monitor
link.
