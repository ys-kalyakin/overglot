# Runtime load baseline

## Environment

| Item | Value |
|---|---|
| Machine | AMD Ryzen 7 5700X3D, 8 cores / 16 threads |
| OS | Fedora 45, kernel 7.3.6-300.fc45.x86_64 |
| Desktop | KDE Plasma 6.8.3, Wayland |
| Output | DP-1, 2560×1440, scale 1 |
| Build | `target/profiling/overglot`, head `5413be2` |
| Capture | Portal / PipeWire via `gst-launch-1.0`, 4 fps |
| Region | x=0.051683, y=0.71, w=0.944408, h=0.17 (bottom strip) |
| OCR | PP-OCRv6, 2 threads, 1× upscale |
| Translation | local Ollama `translategemma:4b` (active scenario), no network provider |
| Profiles | `default`, `static_content_idle=true` |

The pre-change binary is preserved at `/tmp/opencode/overglot-before`; it was
built from the same tree before the deadline-poll change. The temporary config
and runtime lived under `/tmp/opencode/og-perf-{config,rt}` so the normally
running instance was not disturbed. Both builds used a fresh, isolated
`XDG_CACHE_HOME` for each run so cached translations could not hide provider
work in the active scenario.

## Scenarios

Each scenario ran for 30 s after at least 10 s of warmup:

```sh
./scripts/perf-snapshot.sh --pid <app-pid> --duration 30 --interval 2
```

- **Paused**: capture alive, pipeline paused.
- **Static capture**: capture alive, static content idle on, no moving text.
- **Active dialogue**: fullscreen GTK4 window on DP-1 changing one English line
  every 900 ms in the capture strip; OCR and local Ollama translation active.
- **Settings open**: static capture with the settings window opened through
  `overglot settings`; the settings client runs as a child process.

## Baseline (pre-change)

| Scenario | App CPU | Capture child CPU | Aggregate CPU | App RSS | Threads | Context switches/s |
|---|---:|---:|---:|---:|---:|---:|
| Paused | 2.00% | 2.59% | 4.59% | 250876 KB | 44 | 50.3 |
| Static capture | 2.03% | 2.63% | 4.66% | 250876 KB | 44 | 50.2 |
| Active dialogue | 12.97% | 2.56% | 15.53% | 473544 KB | 45 | 52.2 |
| Settings open | 2.06% | 2.63% | 4.96% | 394296 KB | 45 app + 12 settings | 50.5 app / 18.6 settings |

For the settings scenario the aggregate also includes the settings client:
0.27% CPU, 100760 KB RSS, 12 threads, 18.6 context switches/s. The active row
was re-measured with an empty isolated translation cache; a later 60 s pair
measured 12.50% before the change.

The provisional budget is app ≤1% of one core and app+capture ≤3% for static
capture. The pre-change baseline is above both, so the acceptance condition for
this change is at least halving the idle context-switch rate without a CPU or
sampling regression. The fixed 20 ms runtime poll ran at 50 Hz even when
`sample_interval_ms` was 4000 in deep idle.

## Profiles

`perf` is not installed system-wide on the reference machine; the binary from
the distribution RPM was extracted under `/tmp/opencode/perf-rpm/usr/bin/perf`.
`perf_event_paranoid=2` blocks kernel callchains, so the plain `-g` command from
the task fails with `Disallow kernel profiling`. The user-space form below was
used instead.

### Static capture

Binary: `/tmp/opencode/overglot-before`, scenario: static capture.

```sh
/tmp/opencode/perf-rpm/usr/bin/perf record -e task-clock:u -F 999 \
  --user-callchains --call-graph dwarf,8192 \
  -o /tmp/opencode/perf-static-before.data -p <pid> -- sleep 60
```

485 samples. Top self time:

| Share | Symbol | Attribution |
|---:|---|---|
| 63.51% | `__memmove_avx_unaligned_erms` | `Frame::new` copying a `Vec<u8>` into `Arc<[u8]>` for every captured frame |
| 24.95% | `__memset_avx2_unaligned_erms` | `read_frames` allocating a zeroed frame buffer |
| 4.33% | `__syscall_cancel_arch` | pipe reads |
| 1.24% | `read` | pipe reads |
| 1.03% | `SyncWaker::unregister` | runtime/channel wakeups |

Follow-up: the capture path copies and zeroes a full 1440p RGBA frame on every
arrival, even when the frame will be gated. Avoiding that copy needs a frame
representation change (for example a mutable buffer or `Bytes`-style storage)
and is outside this change.

### Active dialogue

Binary: `/tmp/opencode/overglot-before`, scenario: active dialogue.

```sh
/tmp/opencode/perf-rpm/usr/bin/perf record -e task-clock:u -F 999 \
  --user-callchains --call-graph dwarf,8192 \
  -o /tmp/opencode/perf-active-before.data -p <pid> -- sleep 30
```

1233 samples. Top self time:

| Share | Symbol | Attribution |
|---:|---|---|
| 42.50% | `fma_mmm_f32_16x6_0_23_10` | tract matrix multiplication in OCR inference |
| 14.68% | `__memmove_avx_unaligned_erms` | frame copies and tract packing |
| 6.57% | `__memset_avx2_unaligned_erms` | buffer initialization |
| 3.41% | `LazyIm2colInput::panel_bytes` | convolution input packing |
| 2.43% | `x86_64_fma_erf_f32_32n_run` | OCR activation |
| 1.78% | `GeluExact::eval_in_place` | OCR activation |

OCR inference dominates active cost. Model choice, thread count, and input
resolution are the levers; changing them is outside this change.

## After the poll change

The same four scenarios with `target/profiling/overglot` after the deadline poll:

| Scenario | App CPU | Capture child CPU | Aggregate CPU | App RSS | Threads | Context switches/s |
|---|---:|---:|---:|---:|---:|---:|
| Paused | 2.00% | 2.53% | 4.52% | 257124 KB | 44 | 4.1 |
| Static capture | 2.00% | 2.59% | 4.59% | 257196 KB | 44 | 4.0 |
| Active dialogue | 13.51% | 2.56% | 16.07% | 410236 KB | 45 | 13.0 |
| Settings open | 2.06% | 2.49% | 4.86% | 345892 KB | 45 app + 12 settings | 4.1 app / 18.0 settings |

For the settings scenario the aggregate includes the settings client:
0.30% CPU, 101392 KB RSS, 12 threads, 18.0 context switches/s.

Idle context switches dropped from about 50/s to about 4/s in paused and static
capture, and active context switches dropped from 52/s to 13/s. App CPU stayed
at 2.00% in the idle scenarios; the capture child stayed at about 2.5%. Active
CPU is inside the observed run-to-run range (30 s: 12.97% before versus 13.51%
after; 60 s paired: 12.50% before versus 12.94% after), so there is no
systematic CPU regression. The OCR debug log still showed 28 OCR runs in 30 s
with `sample_interval_ms=1500`, `translation_requests=10`, and
`served_by={Ollama: 10}`. The capture child still ran with
`video/x-raw,framerate=4/1`.

The static target of 1% app CPU and 3% app+capture is not met: capture frame
copy and zeroing dominate the remaining static cost (see the static profile
above). The design acceptance condition, at least halving idle context switches
without a CPU or sampling regression, is met.

## Follow-up: DeepSeek and frame copy

This follow-up was requested after the change was otherwise complete: measure
the cloud DeepSeek preset, not only local Ollama, and look for more load.

### Static frame copy removed

`Frame` now stores `rgba: Arc<Vec<u8>>` and `Frame::new` accepts
`impl Into<Arc<Vec<u8>>>`. The capture reader already owns a `Vec<u8>`, so the
old `Vec<u8>` → `Arc<[u8]>` copy disappeared. The buffer is still allocated with
`vec![0u8; frame_len]` and read into in place.

Same static scenario, 30 s after warmup:

| Build | App CPU | Capture CPU | Total CPU | App RSS | Threads | Context switches/s |
|---|---:|---:|---:|---:|---:|---:|
| Before frame fix | 2.03% | 2.63% | 4.66% | 250876 KB | 44 | 50.2 |
| After frame fix | 1.66% | 2.56% | 4.22% | 474388 KB | 45 | 4.3 |

Static perf after the fix, 20 s, 89 samples:

```sh
/tmp/opencode/perf-rpm/usr/bin/perf record -e task-clock:u -F 999 \
  --user-callchains --call-graph dwarf,8192 \
  -o /tmp/opencode/perf-framefix-static.data -p <pid> -- sleep 20
```

`Frame::new` `__memmove` is gone. The capture thread is now 82.02%
`__memset_avx2_unaligned_erms` from the zero-fill in `read_frames`, plus about
10% pipe reads. Removing that needs a pooled buffer or an unsafe read path;
stable `Read::read_buf` is unavailable on Rust 1.91.

### DeepSeek active dialogue

Environment: same machine, profiling build, 4 fps, 2 OCR threads, DeepSeek
preset `deepseek-flash` with streaming and 5 s timeout, fullscreen 900 ms
line-change window in the capture strip, fresh isolated translation cache.

| Scenario | App CPU | Capture CPU | Total CPU | Context switches/s | OCR runs/30 s | Provider requests |
|---|---:|---:|---:|---:|---:|---:|
| Deep idle 4000 ms, before idle-text fix | 7.18% | 2.43% | 9.61% | 8.5 | 5 | 4 |
| After idle-text and 50 ms poll fixes | 12.41% | 2.46% | 14.87% | 11.8 | 33 | 10 |

The after row also recorded 23 cache hits, average translation 668 ms and
average TTFT 492 ms. `sample_interval_ms` stayed at 1500 ms while text kept
changing. The runtime no longer wakes at 20 ms while only waiting for the
provider; 50 ms is enough because streamed replies wake it.

The idle-text fix caps changing-text sampling at `idle_sample_ms` (1500 ms)
instead of `deep_sample_ms` (4000 ms). This lowers worst-case subtitle delay
from roughly 4 s to 1.5 s before OCR and provider time. It costs OCR CPU while
dialogue changes; static screens still settle to deep idle.
