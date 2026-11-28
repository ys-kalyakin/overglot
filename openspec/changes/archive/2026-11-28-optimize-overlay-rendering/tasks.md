# Tasks

## 1. Incremental renderer

- [x] 1.1 Add a render signature and a bounded shaped-layout LRU cache to `TextRenderer`; unit tests must show a repeated text reuses its shape, a new text shapes once, and a font size, family, available width, or slot-line change invalidates the cache. Verify with `cargo test -p overglot-overlay`.
- [x] 1.2 Add a `PanelScratch` with a cached background pixmap, persistent panel pixmap, previous slot fingerprints, and `render_panel_into` returning full or per-slot damage; keep `render_panel` as a wrapper. Unit tests must cover one changed slot, history reordering, a height change forcing a full redraw, and a style change invalidating the background. Verify with `cargo test -p overglot-overlay`.
- [x] 1.3 Add a test-only full-redraw path and assertion tests that an incremental render of append, replace, shrink, placeholder, role-change, and style-change sequences is pixel-identical to a full redraw. Verify the new equality tests pass and all existing `overglot-overlay` tests stay green.
- [x] 1.4 Document the shaped cache, background cache, dirty-slot detection, and full-redraw triggers in `docs/overlay.md`; verify the documented behavior matches the tests added in 1.1-1.3.

## 2. Latest-wins updates

- [x] 2.1 Add `OverlayEvent` (`Rendered`, `Superseded`, `Failed`) and a default `poll_event` method to `OverlayHandle` in `overglot-core`; update the runtime test fake and verify with `cargo test -p overglot-core -p overglot-app`.
- [x] 2.2 Add a pure latest-wins mailbox/coalescer type with unit tests for submit, replace, take, superseded counting, and empty take; wire `show` to the mailbox plus a `calloop::ping::Ping` so it returns after acceptance and the loop renders only the newest panel. Verify the coalescer tests pass and `cargo build -p overglot-overlay` succeeds.
- [x] 2.3 Make `hide` discard a pending show, bump an invalidation epoch, and wait for the hide acknowledgement; make `destroy` discard pending work and join the thread. Unit tests must cover hide-during-pending, destroy-with-pending, and a stale render that is not attached after the epoch changes. Verify with `cargo test -p overglot-overlay`.
- [x] 2.4 Emit `Failed` on render or commit errors and make the next `show` report `Unavailable` when the event channel is closed or the thread has finished; verify with unit tests on the event pump and a closed-handle test.
- [x] 2.5 Document the non-blocking show, latest-wins coalescing, synchronous hide/destroy, and asynchronous error reporting in `docs/overlay.md`; verify the documented ordering matches the tests in 2.2-2.4.

## 3. Buffers, damage, and frame pacing

- [x] 3.1 Add a small buffer ring keyed by panel size and a pure selection helper that reuses a buffer only when its canvas is writable; wire it to `SlotPool` and `Buffer::canvas`. Unit tests must cover reuse, allocation when all buffers are busy, and dropping buffers on a size change. Verify with `cargo test -p overglot-overlay`.
- [x] 3.2 Add rectangle copies from the panel pixmap into the `wl_shm` canvas and map dirty slot indices to pixel rectangles, including padding and rounded-edge safety; unit tests must cover full damage, one-slot damage, adjacent slots, and a last-slot rectangle. Verify with `cargo test -p overglot-overlay`.
- [x] 3.3 Add a pure commit-pacer state machine for immediate idle commits, at most one commit per outstanding `wl_surface.frame`, and hide bypass; wire it to the compositor frame handler. Unit tests must cover first update, updates during an outstanding frame, a frame callback with no pending panel, and hide while a frame is pending. Verify with `cargo test -p overglot-overlay`.
- [x] 3.4 Add an `overlay-bench` example that renders 1, 2, and 5 slots at 1x and 2x with streaming-style updates, supports a `--full` baseline mode, and does not need a Wayland connection. Verify `cargo run --release -p overglot-overlay --example overlay-bench -- --full` runs and prints shape, render, and copy timings.
- [x] 3.5 Document buffer reuse, damage-only commits, frame pacing, and the benchmark command in `docs/overlay.md`; verify the commands run as written.

## 4. Runtime and diagnostics

- [x] 4.1 Add `overlay_renders`, `overlay_last_render_ms`, and `overlay_superseded_updates` to `Diagnostics` plus a `PipelineEvent::OverlayStats` that updates them; verify with `cargo test -p overglot-app` pipeline diagnostics tests.
- [x] 4.2 Drain `OverlayEvent`s in `Runtime::poll_services`, feed `Rendered` and `Superseded` into the pipeline, and on `Failed` drop the handle and report the error through `set_error`. Runtime tests must assert the diagnostic values, the error status, and that the next panel recreates the overlay. Verify with `cargo test -p overglot-app`.
- [x] 4.3 Add a runtime test with a fake overlay that emits events after a delay and a slow render, asserting that pipeline ticks, OCR, and translation dispatch continue and that the newest panel is the one shown. Verify the test passes without sleeping on the overlay.
- [x] 4.4 Document the new diagnostics fields, units, and logging in `docs/overlay.md` and `docs/performance.md`; verify the documented names match `Diagnostics`.
- [x] 4.5 Fix the minimum-visible pacing gap found during live validation: keep the current line in its slot until its translation arrives and remains visible for `min_visible_ms`, even when the visible history has free capacity, and start its clock at `max(visible_since, ready_since)`. Add regression tests and verify `cargo test -p overglot-app --test pipeline` and the workspace suite.
- [x] 4.6 Prevent frame-callback stalls observed during live validation: when the compositor has not delivered a `wl_surface.frame` callback within 50 ms, allow the next accepted panel to commit instead of freezing. Add a pacer timeout test and verify the live overlay keeps updating while the game screen is static.

## 5. Integration and verification

- [x] 5.1 Run `cargo fmt --all -- --check`, `cargo check --workspace`, and `cargo test --workspace`; verify all pass.
- [x] 5.2 Run `cargo clippy --workspace --all-targets` and fix any new warnings in the changed crates; verify it passes.
- [x] 5.3 Run `openspec validate optimize-overlay-rendering --strict`; verify it passes.
- [x] 5.4 Run the release benchmark from 3.4 and record full-vs-incremental results in `docs/performance.md`; verify the recorded numbers match the command output.
- [ ] 5.5 Perform the manual KDE check with a long streamed line and rapid line changes: confirm smooth updates, no stale panel after a newer one, no input capture, correct hide on pause/capture loss, clean destroy on quit, and visible render stats. Record the result in the change notes.

## Workflow follow-up

- Archive the change after review and verification are complete.
- Verify the archived specs, change status, and that the new overlay requirements were merged into `subtitle-overlay` and `auto-translation-pipeline`.
