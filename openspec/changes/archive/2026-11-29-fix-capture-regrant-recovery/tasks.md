# Tasks

## 1. Capture crate: cancellable and bounded starts

- [x] 1.1 Add a `CaptureCancel` handle (atomic flag plus wake-up) and an inherent `PortalBackend::start_cancellable` that selects between the portal open future and cancellation, closing the session on cancel; keep the existing `CaptureBackend::start` working with a never-cancelled handle. Verify with a fake opener test that cancellation returns a cancellation error and leaves no running opener thread.
- [x] 1.2 Make the portal opener join its thread on timeout/cancellation and close the session within the existing close timeout; verify a test where the opener never completes that the attempt returns and no thread or pending session remains.
- [x] 1.3 Expose the bounded start deadline needed by the runtime watchdog (or document the existing portal deadline as the source of truth) and verify the constant/selection with unit tests for token and fresh starts.

## 2. Runtime: replacement semantics and liveness

- [x] 2.1 Replace the current request booleans with a `CaptureSnapshot` (configured output, observed output, start age, last-frame age, token validity) and keep the capture decision helper pure; verify unit tests for every row of the replacement table in `design.md`, including a stuck start, a silent source, a wrong output, a healthy source, and token/no-token starts.
- [x] 2.2 Track the in-flight `CaptureCancel` handle, attempt start time, first-frame deadline, and last-frame time; update the last-frame time for every taken frame even while the picker is active or the pipeline is paused. Verify with a fake `FrameSource` that a frame refreshes liveness and a missing frame does not.
- [x] 2.3 Make `request_capture` cancel and replace an in-flight attempt, and stop/clear/restart a session that is ended, silent, or on the wrong output; verify runtime tests for each path and that a late stale `CaptureStarted` result cannot change the new attempt.
- [x] 2.4 Cancel any in-flight start when a monitor change resets capture, before stopping the old session and clearing the grant; verify the existing monitor-change test plus a new test with a pending cancel handle and a late result.
- [x] 2.5 Add the liveness watchdog to the runtime loop: expire a start that exceeds the safety deadline, require a first frame within the first-frame deadline, and stop a session whose frame gap exceeds the stall deadline. Verify tests that backdate the timestamps and assert the session stops, the pipeline/overlay stop, the grant is cleared, and the status is actionable.
- [x] 2.6 Store observed output separately from requested output, make `active_capture_output` prefer the portal mapping, and use that value in the already-active and target-change checks. Verify tests for mapping present, mapping absent, and a stale token that reports the previous monitor.

## 3. Control protocol: authoritative capture reply

- [x] 3.1 Add `CaptureReply` (`Started`, `StartedWithToken`, `AlreadyActive`, `Error`) with encode/parse support and route `ControlCommand::Capture` through the synchronous control path; verify protocol roundtrip tests and a runtime test for each reply.
- [x] 3.2 Give the capture control call a 10-second client timeout while other commands keep 2 seconds, and update `overglot capture` to print the outcome or error; verify the CLI path with an accept/reply test for the new timeout and reply.

## 4. Settings UI: feedback and refresh

- [x] 4.1 When a monitor selection saves and the previous explicit target differs, immediately mark the grant as needing renewal and show a needs-renewal status before sending `SettingsChanged`; verify a helper test for different monitor, same monitor, and Auto.
- [x] 4.2 Consume the `CaptureReply`: report started / starting with token / already active / specific error, keep a short 500 ms debounce, and never show the waiting-for-dialog message after a failed delivery. Verify mapping tests for every reply and a missing-socket test.
- [x] 4.3 Refresh the status poller and grant refresh without pointer input while the window is attached to a running instance by requesting a 500 ms repaint, and verify manually that a pending request changes the chip/status on its own.
- [x] 4.4 Update `docs/capture.md`, `docs/settings.md`, `docs/usage.md`, and the capture troubleshooting section of `README.md` with replacement semantics, liveness recovery, and the no-restart guarantee; verify the text matches the implementation and the new tests.

## 5. Integration and verification

- [x] 5.1 Run `cargo fmt --all -- --check`, `cargo check --workspace`, and `cargo test --workspace`; verify all pass.
- [x] 5.2 Run `cargo clippy --workspace --all-targets` and `openspec validate fix-capture-regrant-recovery --strict`; verify both pass.
- [ ] 5.3 Manual KDE check: with capture active on monitor A, change to B and press the action while a start is still pending; verify the old attempt closes, B's dialog opens, and no restart/reopen is needed. Cancel the dialog, press again, and verify a fresh dialog. Then start capture, make the stream silent (or revoke permission), and verify the page reaches the needs-renewal state on its own and one press opens a dialog.

## Workflow follow-up

- Archive the change after review and verification are complete.
- Verify the archived specs and change status.
