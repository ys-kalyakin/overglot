# Tasks

## 1. Capture crate: bounded restores and target errors

- [x] 1.1 Add a token-aware restore deadline inside the portal thread: a short deadline when a restore token is supplied and the existing user-interaction deadline without one. Wrap the whole portal future so timeout drops the request/session; verify with a fake opener that never completes and a test asserting the attempt returns a stale-grant error without leaving a running opener.
- [x] 1.2 Add distinct capture errors for a timed-out token restore and a wrong captured output, preserving the existing rejected-token and permission-denied mapping; verify unit tests for token timeout, dialog timeout, cancellation, and wrong-output classification.
- [x] 1.3 Add a mapping validation helper that compares the portal `mapping_id` with the configured output when the connector is known to the compositor, falling back to size calibration when the mapping is absent or unknown; verify unit tests for matching, mismatched, missing, and unknown mappings.

## 2. Runtime capture target state

- [x] 2.1 Add runtime tracking for the configured output used by the active session and a pure capture decision helper (same target, different target, Auto, starting, token present or absent); verify the decision-table unit tests.
- [x] 2.2 On `SettingsChanged`, detect a monitor target change, stop the session and pipeline, hide the overlay, clear the restore token and `capture_granted`, and set a needs-renewal status; verify a runtime test that changes `capture.output` with a fake source and asserts every state and that `ensure_ready` does not auto-start capture.
- [x] 2.3 Keep the session when the same monitor or Auto is selected; verify a runtime test that the capture source, mapping, and token are unchanged.
- [x] 2.4 Replace the silent early return in `start_capture` with the decision helper so an explicit request either starts a fresh portal request, stops a mismatched session first, reports already active, or reports starting; verify runtime tests for each branch and that a mismatched request omits the token.
- [x] 2.5 Validate a started stream against the configured monitor before storing it; on `WrongOutput`, drop the session, clear the token, set `capture_granted = false`, and report both monitor names. Verify runtime tests for mismatch, missing mapping, and Auto.
- [x] 2.6 Handle `RestoreTimedOut` and `RestoreTokenRejected` identically in the runtime: clear the token, mark permission incomplete, and expose a retryable status. Verify a runtime test for each error and that the next request starts without a token.

## 3. Settings UI feedback and grant state

- [x] 3.1 Make `CommandSink::send` return the control result and have both capture buttons report a connection failure inline instead of showing the waiting-for-dialog message; verify a settings test for a missing control socket and a successful reply.
- [x] 3.2 Initialize the settings grant state from the persisted token, refresh it from the runtime-owned token and active status on the existing 750 ms poll, and stop the status poller from re-asserting a cleared grant; verify tests for external grant, external clear, and active capture.
- [x] 3.3 Add a distinct starting status and needs-renewal copy on the Capture page and setup checklist, and read grant state from the refreshed runtime value rather than the draft token; verify page/setup tests for monitor changed, starting, already active, and successful regrant.
- [x] 3.4 Update the setup facts tests so a monitor change marks capture permission incomplete and a successful regrant completes it; verify the setup checklist transitions.

## 4. Documentation

- [x] 4.1 Update `docs/capture.md` and the capture section of `README.md` with monitor-change invalidation, bounded token restores, wrong-output rejection, and request semantics; verify the documented behavior matches the runtime and capture tests.
- [x] 4.2 Update `docs/settings.md` and `docs/usage.md` with the Capture page permission states, the monitor-change flow, and the updated troubleshooting steps; verify the documented flow matches the settings tests.

## 5. Integration and verification

- [x] 5.1 Run `cargo fmt --all -- --check`, `cargo check --workspace`, and `cargo test --workspace`; verify all pass.
- [x] 5.2 Run `cargo clippy --workspace --all-targets` and fix any new warnings in the changed crates; verify it passes.
- [x] 5.3 Run `openspec validate fix-capture-monitor-switch --strict`; verify it passes.
- [ ] 5.4 Perform the manual KDE check: capture monitor A, move the game to B, select B, verify the old stream stops and B's dialog opens on the next request; cancel and confirm no automatic retry; grant B and verify OCR/overlay resume. Record the result in the change notes.

## Workflow follow-up

- Archive the change after review and verification are complete.
- Verify the archived specs and change status.
