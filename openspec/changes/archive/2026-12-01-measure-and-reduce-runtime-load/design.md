# Design

## Context

See `proposal.md` - Why. The runtime currently wakes every 20 ms
(`crates/overglot-app/src/runtime/mod.rs`, `recv_timeout`) and polls capture,
OCR, translation, overlay events, picker, tray status, and the control channel
on every wake. Capture itself is paced separately by the sampling interval.
Diagnostics already carry last-duration values and many counters, but no
cumulative stage time, so the existing debug line cannot answer "how much CPU
did OCR use over this minute".

The measurement surface today is split: `overlay-bench` covers rendering,
`overglot-ocr` fixture tests print recognition timing, and `docs/book/en/src/performance.md`
records older numbers with a live portal measurement still pending. There is
no sampler for the running process tree and no profiling build profile.

## Goals / Non-Goals

**Goals:**

- One zero-dependency command that measures app and capture-child load for a
  chosen window, with machine-readable output for the performance page.
- Cumulative stage accounting that makes CPU attributable without a
  trace-subscriber or debug build.
- A reproducible before/after protocol around four reference scenarios.
- A small runtime change that removes the fixed 20 ms wake when nothing is
  pending, without changing sampling, command latency, or streaming updates.
- A profiling profile and documented `perf` commands for function-level
  hotspots beyond this change.

**Non-Goals:**

- Building an in-app profiler, metrics endpoint, or UI dashboard.
- Pausing the GStreamer session while idle (session restart and resume latency
  make it a separate change).
- Changing OCR models, threads, capture rate, or translation providers.
- Setting hard CI performance gates; a shared CI machine is too noisy. The
  budget check is a documented manual protocol on the reference machine.

## Decisions

### D1: `/proc` sampler instead of a new dependency or `pidstat`

`scripts/perf-snapshot.sh` reads `/proc/<pid>/stat` for user/system ticks,
`/proc/<pid>/status` for `VmRSS`, `Threads`, and context-switch fields, and
builds the process tree from `/proc/*/stat` parent IDs. CPU share is delta
ticks over `getconf CLK_TCK` and elapsed wall time; context switches are
reported per second. It prints one row per process plus an aggregate and has a
`--self-check` mode that samples a short-lived `sleep` child.

Alternatives: `pidstat` (extra package, no child-tree aggregation),
`psrecord`/`py-spy` (Python dependency), and a Rust `sysinfo` helper (new
dependency and build surface). `/proc` is Linux-only, which matches the
supported platform.

The script is intentionally a measurement tool, not a test harness: it never
executes the application, because capture needs a live portal session and
should not be automated in CI.

### D2: Cumulative counters in the existing `Diagnostics`

Add saturating totals to `Diagnostics`:

- `ocr_total_ms`, alongside the existing `ocr_runs`;
- `translation_total_ms` and `translation_ttft_total_ms`, alongside
  `translation_requests`;
- `overlay_total_ms`, alongside `overlay_renders`;
- `frames_skipped_ocr_busy`, and reuse `frames_seen`,
  `frames_skipped_unchanged`, `frames_skipped_paused`, and
  `frames_skipped_idle` for the other skip reasons.

Update totals at the same sites that already set `last_*_ms` or increment the
counters. The existing 2 s debug line prints totals, counts, and integer
averages computed with a zero guard. No tracing spans: a span per frame would
add overhead exactly where the measurement is supposed to be cheap, and the
existing diagnostics path already crosses the runtime boundary.

Alternative: a histogram for p50/p95 per stage. Rejected for this change: the
external profiler and the stage totals answer the hotspot question; a histogram
adds memory and API surface without a consumer yet.

### D3: Deadline-driven runtime poll, active cadence while work is pending

The runtime loop replaces the fixed 20 ms timeout with a computed delay:

- 20 ms when `Pipeline::needs_local_poll()` is true (OCR in flight, queued
  frame, display queue, in-place queue);
- 50 ms when only translation work is pending: the pipeline has queued or
  pending lines, or the translation service has in-flight or queued requests.
  Streamed deltas still wake the loop, so this only removes redundant idle
  wakeups while the provider is thinking;
- otherwise the nearest of: the next capture sample deadline, the pipeline's
  next timer deadline (settle, linger, in-place hide/show), and a 250 ms cap;
- at least 20 ms, so a due timer cannot spin the loop.

`Pipeline` exposes `needs_local_poll()`, `needs_active_poll()`, and
`next_deadline_ms()` as read-only queries over its existing fields. Control commands still wake
`recv_timeout` immediately, so command latency does not depend on the timeout.
The capture poll keeps using `next_sample_due_ms`, so the configured fps and
the idle ladder are preserved.

Alternative: an event-driven waker wired into OCR, translation, overlay, tray,
and control channels. That is the right long-term shape, but it touches every
service and its shutdown path for a smaller incremental win than the deadline
poll. A 50 ms fixed timeout was also rejected: it does not stop idle wakeups,
only halves them, and it adds streaming latency.

### D4: Profiling profile and documented `perf`

Add to the workspace `Cargo.toml`:

```toml
[profile.profiling]
inherits = "release"
debug = 1
```

`debug = 1` keeps line tables for readable `perf report` output without the
full release DWARF cost. The performance page documents:

```sh
cargo build --profile profiling -p overglot-app
./scripts/perf-snapshot.sh --name overglot --duration 30
perf stat -p <pid> -- sleep 30
perf record -F 99 -g -p <pid> -- sleep 30
perf report
```

The sampler answers "how much", `perf` answers "where". Both results go in the
change notes and the performance page.

### D5: Reference scenarios and baseline order

Measure before changing the loop, in this order, each for 30 s after a 10 s
warmup:

1. **paused** - pipeline paused, capture session still alive;
2. **static capture** - capture active, static subtitle, idle mode on;
3. **active dialogue** - a scripted test scene or repeated fixture line at the
   normal cadence, local provider to avoid network variance;
4. **settings open** - settings window visible, capture active.

For each: app CPU, capture-child CPU, aggregate CPU share, RSS, threads, and
context switches. Record the machine, build profile, fps, region size, and OCR
threads in `docs/book/{en,ru}/src/performance.md` and in `notes.md`. Then apply
the D3 change and repeat the same four runs. The proposal's provisional budget
for `static capture` on the reference machine is app CPU at or below 1% of one
core and app plus capture child at or below 3%; if the baseline already exceeds
it, the change must at least halve the app's idle context-switch rate with no
worse CPU and no sampling regression.

### D6: Other hotspots are recorded, not silently expanded into this change

`perf` may expose a larger cost than the runtime loop, for example GStreamer
decode while idle or OCR on low-contrast frames. Any such finding is recorded
with a profile excerpt and a proposed follow-up in `notes.md`; only the D3
change is implemented here. This keeps the change reviewable and avoids
optimizing a guess.

## Risks / Trade-offs

- [Longer sleeps delay OCR result handling] → local OCR/display work forces
  the 20 ms cadence; only network-only waits use 50 ms, and quiet states use
  longer deadlines.
- [A missed deadline stalls settle, linger, or a hide] → `next_deadline_ms`
  includes settle, linger, and in-place deadlines, and the loop caps the delay
  at 250 ms, so a bug degrades to the old cadence rather than a hang.
- [New totals overflow or skew averages] → saturating adds and a zero-count
  guard; averages are integer milliseconds, which is enough at these durations.
- [Context-switch counting differs across kernels] → the script reports what
  `/proc/<pid>/status` exposes; the performance page states that before/after
  comparisons use the same machine and kernel.
- [The baseline is hardware-specific] → the page already labels the reference
  machine and keeps other machines' numbers separate instead of overwriting it.
- [Script parsing breaks on unusual process names] → process names in the
  Overglot tree are `overglot` and `gst-launch-1.0`; the self-check covers the
  sampling and aggregation path, and unknown fields fail loudly.
