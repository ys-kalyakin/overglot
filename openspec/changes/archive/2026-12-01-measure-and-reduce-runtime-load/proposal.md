# Proposal

## Why

Overglot promises to stay out of the game's way, but its live cost is not
measured: the last performance note still says that a live portal idle/active
measurement is pending, the pipeline exposes only the most recent OCR and
overlay durations, and there is no repeatable way to attribute CPU between the
runtime loop, the GStreamer child, OCR, translation, and the overlay. Without a
baseline, "reduce load" changes are guesses, and a regression can ship unseen.

## What Changes

- Add `scripts/perf-snapshot.sh`, a dependency-free sampler for a running
  Overglot process tree. It reports per-process and aggregate CPU, RSS, thread
  count, and context switches over a configurable window, so the app and its
  `gst-launch-1.0` child can be compared separately.
- Add a `profiling` Cargo profile (release plus line tables) and document the
  matching `perf stat` / `perf record` commands, so a CPU hotspot can be
  attributed to a function instead of only to a stage.
- Extend pipeline diagnostics with cumulative OCR, translation, and overlay
  work totals plus forwarded/skipped frame counts. The existing periodic
  diagnostics line gains per-stage averages, so CPU can be matched to work.
- Record a baseline on the reference machine for four scenarios: paused,
  static capture, active dialogue, and settings window open. Publish the
  numbers and the measurement commands in both language editions of the
  performance page.
- Reduce idle runtime overhead found by the baseline: when no OCR,
  translation, settling, reveal, or overlay work is pending, the runtime loop
  sleeps until the next capture sample deadline instead of waking every 20 ms.
  The active cadence returns as soon as work is pending.
- Re-measure the same scenarios after the fix and record before/after numbers,
  including the GStreamer child, in the performance page.

Out of scope: changing the default capture rate, OCR thread count, or model;
pausing or restarting the GStreamer session in idle; GPU/overlay rendering
changes; provider latency; and any new settings or UI controls.

## Capabilities

### New Capabilities

- `runtime-performance`: how live system load is measured, what work
  accounting the app exposes, which reference scenarios and budgets apply, and
  how the runtime behaves when no pipeline work is pending.

### Modified Capabilities

- `auto-translation-pipeline`: the diagnostics requirement gains cumulative
  per-stage work totals and forwarded/skipped frame counters alongside the
  existing last-duration values.

## Impact

- `crates/overglot-app/src/runtime/mod.rs`: adaptive poll deadline and the
  diagnostics log.
- `crates/overglot-app/src/pipeline/state.rs`: cumulative stage totals and
  counters in `Diagnostics`; updates at the existing OCR, translation, and
  overlay result sites.
- `crates/overglot-app/src/pipeline/idle.rs` or `state.rs`: a read-only
  "work pending" query used by the runtime deadline.
- `Cargo.toml`: a `profiling` profile; no dependency changes.
- `scripts/perf-snapshot.sh`: new measurement script with a documented
  invocation and self-check.
- `docs/book/en/src/performance.md` and `docs/book/ru/src/performance.md`:
  scenario table, baseline, before/after, and profiling commands.
- `README.md` / `README.ru.md`: only if the documented build or performance
  claims change.
- No config schema, settings, packaging, or translation behavior changes.
