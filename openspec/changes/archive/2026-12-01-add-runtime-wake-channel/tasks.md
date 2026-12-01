# Tasks

## 1. Wake primitive

- [x] 1.1 Add `overglot-core/src/wake.rs` with `Wake` and `WakingSender<T>`, export both from the crate root, and verify unit tests cover coalescing, cloning, the no-op default, a disconnected receiver, and event-before-wake ordering; run `cargo test -p overglot-core wake`.

## 2. Service and probe producers

- [x] 2.1 Add `OcrService::start_with_wake` while keeping `start` as the no-op-wake form; the worker sends warmup/results through `WakingSender`, and a test receives a wake after a result; run `cargo test -p overglot-app ocr_service`.
- [x] 2.2 Add `TranslationService::with_wake` and route streamed deltas plus finished events through `WakingSender`; verify a delta and a completion each wake the receiver; run `cargo test -p overglot-app translation_service`.
- [x] 2.3 Give `OllamaProbe` a wake and use `WakingSender` for its background result; verify a completed probe wakes the receiver and still updates the cached health; run `cargo test -p overglot-app engines`.

## 3. Capture producer

- [x] 3.1 Add `LatestFrame::with_wake`, wake after `publish` and `mark_ended_with`, and keep the latest-only behavior; verify tests receive one coalesced wake for several publishes and a wake on stream end; run `cargo test -p overglot-capture latest`.
- [x] 3.2 Add `CaptureBackend::set_wake` with a default no-op, override it in `PortalBackend`, and pass the wake into the session's `LatestFrame`; verify the backend test observes a frame wake; run `cargo test -p overglot-capture`.

## 4. Overlay and interaction producers

- [x] 4.1 Add `OverlayBackend::set_wake` with a default no-op and make the layer-shell backend wake the runtime after rendered, superseded, and failed events; verify a fake event sink test observes those wakes; run `cargo test -p overglot-overlay`.
- [x] 4.2 Add `PickerSession::start_with_wake`, `PositionSession::start_with_wake`, and `HistorySession::start_with_wake`, keeping `start` as the no-op-wake form, and send results through `WakingSender`; verify result wakes with a unit test around the shared sender; run `cargo test -p overglot-overlay`.

## 5. Complete pipeline deadlines

- [x] 5.1 Extend `Pipeline::next_deadline_ms()` with visible-line `min_visible_ms` holds and the in-place previous-card transition expiry; verify fake-clock tests show `pump_display` and in-place transitions occur at those deadlines without a 20 ms poll; run `cargo test -p overglot-app pipeline`.
- [x] 5.2 Audit `on_tick` and `refresh_in_place` for any remaining “wait for time to pass” return without a deadline, add coverage for settle, linger, in-place hide/show, and missing-text grace; run the pipeline suite again.

## 6. Runtime wait loop

- [x] 6.1 Replace the runtime command sender with `CommandSender = WakingSender<RuntimeCommand>` in control, tray, loader, and capture-starter threads; verify a command sent while the receiver is blocked wakes it; run `cargo test -p overglot-app commands`.
- [x] 6.2 Add `Runtime::wait_duration()` covering the next sample only while forwarding, pipeline deadlines, capture start/first-frame/stall watchdogs, pending capture gate, periodic setup, engine probe, and diagnostics log; verify unit tests for each deadline and for an already-due deadline; run `cargo test -p overglot-app runtime`.
- [x] 6.3 Switch `Runtime::run` to `wake_rx.recv_timeout(wait_duration)`, drain all queued commands with `try_recv`, then run the existing poll sequence; remove `poll_delay` and the fixed poll constants; verify idle command handling, sample cadence, and a simulated service wake with runtime tests; run `cargo test -p overglot-app`.

## 7. Reference verification and docs

- [x] 7.1 On the reference KDE Wayland machine, build the profiling binary and measure paused, static capture, active DeepSeek dialogue, and settings open for 30 s after 10 s warmup with `scripts/perf-snapshot.sh`; record app/capture/aggregate CPU, RSS, threads, context switches, and sampling interval in `notes.md`. Note any unavailable scenario instead of substituting a different workload.
- [x] 7.2 Add the wake-channel behavior and before/after reference numbers to `docs/book/en/src/performance.md` and `docs/book/ru/src/performance.md`; verify `scripts/check-docs-parity.sh` and `scripts/build-docs.sh` pass.
- [x] 7.3 Run `cargo fmt --check`, `cargo check --workspace --all-targets`, `cargo test --workspace`, `scripts/check-docs-parity.sh`, `scripts/build-docs.sh`, and `openspec validate add-runtime-wake-channel --strict`.

## Workflow follow-up

- Review the diff, then archive the change with `openspec-archive-change`.
