# Proposal

## Why

After a portal capture session ends, reconnecting from settings or `overglot capture` can appear to do nothing: the runtime logs a new attempt but no portal dialog opens and no error arrives. The cause is that `ashpd` caches one process-global D-Bus connection. Every portal start creates a new thread with its own runtime, but all of them reuse that cached connection. Once the first portal thread exits, later `Screencast::new`/`create_session` calls hang before sending any ScreenCast request, so the button only works after restarting the application.

## What Changes

- Give every portal capture attempt its own `zbus::Connection` and build the `Screencast` proxy with `Screencast::with_connection`, instead of relying on ashpd's process-global cached connection.
- Bound connection creation, `CreateSession`, and the initial proxy setup with a 10-second setup timeout, and make the whole setup cancellable so a superseded attempt exits and can be reaped.
- Add an ignored live regression test that runs two sequential portal sessions in one process and verifies frames arrive from both.
- Document the fresh-connection rule and the setup timeout in the capture troubleshooting docs.

Out of scope:

- Changing the portal selection dialog, monitor-selection behavior, or restore-token format.
- Adding automatic retry loops; reconnect remains user-initiated.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `screen-capture`: portal reconnects use a fresh connection per attempt, and connection/session setup is bounded and cancellable so a dead previous attempt cannot block recovery.

## Impact

- `crates/overglot-capture/src/portal.rs`: per-attempt connection, setup timeout, cancellation.
- `crates/overglot-capture/tests/portal_live.rs`: two-session regression coverage.
- `docs/capture.md`: lifecycle and diagnostics notes.
- No configuration schema, UI, or restore-token changes.
