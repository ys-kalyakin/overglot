# Runtime wake channel measurements

## Environment

- Machine: AMD Ryzen 7 5700X3D, 16 threads, Fedora 45, KDE Plasma 6.8.3 Wayland,
  kernel 7.3.6.
- Display: DP-1, 2560x1440, scale 1.
- Build: `cargo build --profile profiling -p overglot-app --bin overglot`.
- Capture: XDG Desktop Portal at 4 fps, region x=0.051683 y=0.71
  w=0.944408 h=0.17, PP-OCRv6 with 2 threads.
- Profile `default`, `static_content_idle=true`, translation `openai`
  (DeepSeek preset, `deepseek-flash`, streaming).
- Each scenario: 10 s warmup, then 30 s with
  `scripts/perf-snapshot.sh --duration 30 --interval 2`.
- "Before" is the same machine and scenarios after the preceding
  `measure-and-reduce-runtime-load` change (deadline polling, frame-buffer
  sharing), immediately before this wake-channel change.

## CPU and context switches

| Scenario | App CPU before | App CPU after | Capture CPU before | Capture CPU after | Total before | Total after | Ctx/s before | Ctx/s after |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Paused | 2.00% | 1.53% | 2.53% | 2.46% | 4.52% | 3.99% | 4.1 | 4.7 |
| Static capture | 1.66% | 1.56% | 2.56% | 2.46% | 4.22% | 4.02% | 4.3 | 4.9 |
| Active dialogue (DeepSeek) | 12.41% | 12.04% | 2.46% | 2.43% | 14.87% | 14.47% | 11.8 | 10.6 |
| Settings open | 2.06% | 1.80% | 2.49% | 2.53% | 4.86% | 4.63%* | 4.1 | 5.7 |

\* Settings total includes the separately measured settings child.

The active row is from a `RUST_LOG=debug` run, so it includes diagnostic
logging. A matching `RUST_LOG=info` run measured 11.71% app / 2.46% capture /
14.17% total. Run-to-run variance for the active scenario is about ±0.5
percentage points.

Settings child: 0.30% CPU, 12 threads, 103288 KB RSS, 17.9 ctx/s after;
0.27%, 12 threads, 18.6 ctx/s before. The process-tree snapshot included the
child's startup window (0.80%); the stable figure is 0.30%.

Memory and thread counts were not stable across the two builds: static after
the wake change used 216432 KB RSS and 28 threads, versus 474388 KB and 45
threads before. Active and settings runs both reported 45 threads. This is not
attributed to the wake channel; compare CPU and context switches as the
controlled metrics.

## Stage latency

| Metric | Before | After |
|---|---:|---:|
| Sample interval | 1500 ms | 1500 ms |
| OCR runs per 30 s | 33 | 31 |
| OCR average | 112 ms | 100 ms |
| Translation requests per 30 s | 10 | 9 |
| Translation TTFT average | 492 ms | 504 ms |
| Translation total average | 668 ms | 680 ms |
| Pause/resume control round trip | ~50 ms | 48.96 ms average, 50.13 ms max |

The OCR and provider differences are within run-to-run noise. The sampling
interval is unchanged.

The control round trip is not improved by the wake channel: the control accept
loop in `runtime/commands.rs` polls its socket with a 50 ms sleep on
`WouldBlock`. That thread, not the runtime wait, sets the ~50 ms floor.

## What changed and what did not

- Context switches for the active scenario moved from 11.8/s to 10.6/s.
  Settings moved from 4.1/s to 5.7/s; static and paused stay at capture rate
  (about 4-5/s), because each incoming frame is a real event.
- CPU did not improve meaningfully. Static capture is still dominated by
  zero-filling the capture buffer (`vec![0u8; frame_len]`), which is outside
  this change. Active CPU is dominated by OCR inference.
- The wake channel removes timeout-based discovery. It replaces the fixed
  20/50/250 ms poll cadence with blocking on events and real deadlines, but it
  is not a CPU optimization.

## Raw files

- `/tmp/opencode/og-perf-wake-paused.txt`
- `/tmp/opencode/og-perf-wake-static.txt`
- `/tmp/opencode/og-perf-wake-active.txt`
- `/tmp/opencode/og-perf-wake-active-debug.txt`
- `/tmp/opencode/og-perf-wake-settings-app.txt`
- `/tmp/opencode/og-perf-wake-settings-child.txt`
- `/tmp/opencode/og-perf-wake.log`
- `/tmp/opencode/og-perf-wake-debug.log`
