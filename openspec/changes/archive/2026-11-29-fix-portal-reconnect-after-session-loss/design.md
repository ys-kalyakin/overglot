# Design

## Context

`overglot-capture/src/portal.rs` starts each portal attempt in its own thread with a current-thread Tokio runtime. The opener previously called `ashpd::desktop::screencast::Screencast::new()`, which in ashpd 0.14.3 resolves through a process-global `OnceLock<zbus::Connection>` (`src/proxy.rs`). All portal threads therefore shared one connection even though each ran its own runtime and exited when its session ended.

After the first thread exited, later `Screencast::new`/`create_session` calls never reached the portal: a D-Bus monitor showed no `CreateSession`, `SelectSources`, or `Start` calls, while `busctl` still answered ScreenCast property reads. The runtime accumulated `overglot-portal` threads in `ep_poll` and repeated reconnect presses only added more. Restarting the process made the first attempt work again. The setup calls were also outside both the portal timeout and the cancellation select, so `wait_for_started` could block joining a thread that never observed cancellation.

## Goals / Non-Goals

**Goals:**

- Make every portal attempt independent of the lifecycle of earlier attempts.
- Keep connection/session setup bounded and cancellable.
- Preserve the existing token restore, dialog, timeout, and session-close behavior.

**Non-Goals:**

- Supporting multiple simultaneous portal sessions.
- Changing the portal dialog UX or restore-token persistence.
- Replacing the portal with another capture backend.

## Decisions

### Dedicated connection per attempt

Call `ashpd::zbus::Connection::session()` inside each portal attempt and construct the proxy with `Screencast::with_connection(connection)`. The connection is owned by that attempt's runtime/thread and drops when the thread exits, so a stale connection cannot poison later attempts. The connection is passed through to `Session::from_unique_name`, keeping request/session paths consistent.

Alternative: keep the ashpd global connection and restart the app on failure. Rejected because it preserves the hang and contradicts the reconnect behavior the UI promises.

Alternative: keep one long-lived portal thread for the process. Rejected for this fix: it would require a larger lifecycle refactor and serialization of sessions, while the per-attempt connection is a small, testable change.

### Bound and cancel the entire setup

Wrap connection creation, `Screencast::with_connection`, and `create_session` in `tokio::time::timeout(PORTAL_SETUP_TIMEOUT, setup)` with `PORTAL_SETUP_TIMEOUT = 10s`, and select the setup future against `cancel.cancelled()`. A timed-out setup returns a backend error; a cancelled setup returns `CaptureError::Cancelled`. The existing `start_timeout` still governs the user-facing dialog/restore phase after setup.

This guarantees the portal thread exits even if the portal stops answering, so `wait_for_started`'s join cannot hang indefinitely.

### Regression coverage

Extend the ignored `portal_live` test to start a second portal session in the same process after stopping the first, using the first session's restore token. Before the fix, the second `backend.start` hung; after the fix, both sessions deliver frames. The test remains ignored because it needs a live desktop portal and permission.

## Risks / Trade-offs

- **One extra D-Bus connection per attempt** → negligible for reconnect frequency; the connection is small and bounded by the attempt lifetime.
- **A 10-second setup deadline may be short on an overloaded system** → the deadline covers only local D-Bus/session creation, not the user dialog; 10 seconds is generous for that phase and the user can retry.
- **Cancelling setup may leave a portal request object** → dropping the connection closes the client side and the portal expires abandoned requests; the next attempt uses a new connection and cannot collide with it.
- **Ignored live test is not part of CI** → the existing live portal test is already manual; the regression scenario is documented and can be run explicitly with a real portal.

## Migration Plan

No migration or config change. The first session continues to store its restore token as before. Rollback is a revert of `portal.rs`, the live test, and the docs note.
