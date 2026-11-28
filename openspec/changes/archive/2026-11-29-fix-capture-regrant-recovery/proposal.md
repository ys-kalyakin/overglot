# Proposal

## Why

After a monitor change or a lost capture permission, the settings action that is
supposed to request a new grant can appear to do nothing until the whole
application restarts. The runtime currently treats any existing start or
session as authoritative: an explicit request while `capture_starting` only
reports "Starting capture", and a request while a source exists only reports
"already active", even when that start or session is stale (the portal dialog
was abandoned, a token restore hung, the stream stopped producing frames
without reporting end-of-stream, or it still belongs to the previous monitor).
The user has no way to force a fresh portal request short of restarting.

## What Changes

- Make an explicit **Запросить захват / Переподключить захват** authoritative:
  cancel and replace a stale in-flight start, and stop an active session that is
  not healthy for the configured monitor instead of reporting it as already
  active.
- Add a capture liveness watchdog: a start that produces no stream within a
  bounded deadline, or a session that stops delivering frames without ending,
  is treated as stale, stopped, its grant cleared, and reported with an
  actionable status.
- Treat a monitor change as cancellation of any in-flight portal start for the
  old target, so the next request cannot collide with a previous dialog or
  restore.
- Make the portal start attempt cancellable and always cleaned up when it is
  abandoned, timed out, or invalidated.
- Make the settings permission action use the request result, refresh the grant
  and runtime state promptly, and repaint while a request is pending so one
  press after a failure either opens the system dialog or explains exactly why
  it did not.
- Add regression coverage for monitor changes and permission loss while a start
  is pending or a session has gone silent, plus a manual KDE verification step.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `screen-capture`: explicit requests replace stale starts and unhealthy
  sessions, capture starts/sessions have bounded liveness, and a monitor change
  cancels in-flight attempts instead of leaving a request that blocks recovery.
- `app-settings`: the capture permission action stays responsive after monitor
  changes and grant loss, consumes the request outcome, and refreshes state
  without reopening the window or restarting the application.

## Impact

- `crates/overglot-app/src/runtime/capture.rs` and `runtime/mod.rs`: request
  decision table, start cancellation, session health/liveness tracking,
  stale-session teardown, and status reporting.
- `crates/overglot-capture/src/portal.rs`: cancellable/abandonable start
  attempts and guaranteed session cleanup.
- `crates/overglot-app/src/settings_ui/{mod,pages}.rs`: request feedback,
  immediate state after monitor selection, periodic refresh/repaint, and
  actionable error copy.
- `crates/overglot-settings/src/control.rs`: only if the request needs a
  structured outcome rather than the optimistic `Ok` reply.
- Docs: `docs/capture.md`, `docs/settings.md`, `docs/usage.md`, and the capture
  troubleshooting section of `README.md`.
- No config schema change; existing restore tokens remain readable and are
  cleared only when the target changes or the attempt is found stale.
