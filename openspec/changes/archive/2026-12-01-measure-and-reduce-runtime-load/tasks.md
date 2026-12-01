# Tasks

Measurement tasks 4.1, 4.3, and 5.1 need the reference KDE Wayland session
with a real portal capture; record that dependency in `notes.md` if they cannot
run in the current environment.

## 1. Measurement tooling

- [x] 1.1 Add `scripts/perf-snapshot.sh` with `--pid`/`--name`, `--duration`, `--interval`, aggregate totals, per-process rows, and `--self-check`; verify `./scripts/perf-snapshot.sh --self-check` exits zero and `./scripts/perf-snapshot.sh --name no-such-overglot` exits non-zero without rows
- [x] 1.2 Add the `[profile.profiling]` release-plus-line-tables profile to the workspace `Cargo.toml`; verify `cargo build --profile profiling -p overglot-app` succeeds and `perf report` can resolve Overglot symbols from that binary
- [x] 1.3 Document the sampler, `perf stat`, and `perf record` commands in `docs/book/en/src/performance.md` and `docs/book/ru/src/performance.md`; verify `scripts/check-docs-parity.sh` and `scripts/build-docs.sh` pass

## 2. Stage work accounting

- [x] 2.1 Add cumulative OCR, translation, TTFT, and overlay totals plus the OCR-busy skip counter to `Diagnostics`, updating them at the existing result sites; verify new unit tests cover accumulation, saturating adds, and zero-count averages
- [x] 2.2 Add per-stage average accessors with a zero-count guard and print totals, counts, and averages in the existing periodic diagnostics log; verify the log line is covered by a unit test or an `RUST_LOG=debug` run that shows the new fields
- [x] 2.3 Extend the existing pipeline diagnostics tests to assert forwarded, unchanged, OCR-busy, paused, and idle-locked frame counts after a mixed frame sequence; verify `cargo test -p overglot-app` passes

## 3. Deadline-driven runtime poll

- [x] 3.1 Add read-only `Pipeline::needs_active_poll()` and `Pipeline::next_deadline_ms()` over existing state (OCR in flight, queued lines, display and translation queues, settle, linger, in-place deadlines); verify focused unit tests for active work, an exact settle deadline, and an otherwise idle pipeline
- [x] 3.2 Replace the fixed 20 ms `recv_timeout` with a computed poll delay that stays at 20 ms while work is pending, otherwise uses the nearest sample or pipeline deadline capped at 250 ms, and never drops below 20 ms; verify unit tests cover active, static, paused, and due-deadline cases and `cargo test -p overglot-app` passes
- [x] 3.3 Confirm command handling is unchanged by keeping `recv_timeout` on the command channel; verify the existing control-socket/tray tests pass and a manual `overglot status` call returns while the app is idle

## 4. Baseline, docs, and profile

- [x] 4.1 On the reference machine, build the profiling binary and record the four pre-change scenarios (paused, static capture, active dialogue, settings open) for 30 s after 10 s warmup with `scripts/perf-snapshot.sh`; verify `notes.md` has four rows with app CPU, capture-child CPU, aggregate CPU, RSS, threads, and context switches plus the machine/build/fps/region/OCR-thread metadata
- [x] 4.2 Fill the baseline table and scenario definitions into both language editions of the performance page; verify both pages list the same scenarios and numbers and `scripts/check-docs-parity.sh` passes
- [x] 4.3 Run `perf record -F 99 -g` for the static and active scenarios, record the top functions and any hotspot that belongs to a follow-up change in `notes.md`; verify every profile excerpt names the binary, scenario, and command used

## 5. After the fix

- [x] 5.1 Repeat the same four scenarios after the deadline-driven poll change and add before/after columns to both performance pages and `notes.md`; verify the idle context-switch rate drops, app and capture-child CPU do not regress, and capture still forwards at the configured fps
- [x] 5.2 Run the full verification sweep: `cargo fmt --check`, `cargo check --workspace`, `cargo test --workspace`, `scripts/check-docs-parity.sh`, `scripts/build-docs.sh`, and `openspec validate measure-and-reduce-runtime-load --strict`; verify all pass

## Workflow follow-up

- Archive the change after the review requirements are satisfied.
