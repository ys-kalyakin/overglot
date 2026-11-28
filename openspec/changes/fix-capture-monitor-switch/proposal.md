# Proposal

## Why

Moving the game to another monitor and selecting that monitor in settings leaves
the application capturing the old one or waiting silently. A change to
`capture.output` does not stop the active portal session and does not invalidate
the stored restore token. The next **Запросить захват** is ignored while the old
session exists; when the old monitor is gone, KDE tries to restore the stale
grant without showing a dialog and the application reports only a generic
120-second timeout. The user cannot complete a monitor switch without restarting
and removing the token by hand.

## What Changes

- Treat a change to a different explicit game monitor as a capture-target
  change: stop the current portal session, stop OCR/translation and hide the
  overlay, mark capture permission as needing renewal, and clear the stored
  restore token because it belongs to the previous selection.
- Make **Запросить захват** always effective. If the configured monitor differs
  from the active session, first stop the old session and start a new portal
  request without the stale token so the system dialog appears. If the same
  monitor is already capturing, report that no new grant is needed instead of
  silently doing nothing.
- Bound token-based restores: a stored grant that produces no stream within a
  short timeout is treated as stale, cleared, and reported with an actionable
  "grant again" message. A timed-out portal attempt must not leave a dangling
  request or dialog behind.
- After a stream starts, compare the portal's reported output with the configured
  game monitor. If the portal restored a different monitor, stop the session,
  clear the grant, and report the mismatch instead of translating from the wrong
  screen.
- Make the settings UI distinguish "granted for the current monitor", "needs a
  new grant", "starting", and an unreachable runtime; surface control-channel
  failures instead of always claiming to wait for a system dialog.
- Update the capture, settings, and usage documentation and add regression
  tests.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `screen-capture`: a monitor change invalidates the old consent; capture
  requests force a fresh dialog when the target differs, stale token restores
  time out and are cleared, and a wrong-monitor stream is rejected.
- `app-settings`: the Capture page reflects the runtime-owned grant state for
  the selected monitor, shows regrant and start states, and reports a failed
  control request.

## Impact

- `crates/overglot-app/src/runtime.rs`: capture target tracking, stop/restart
  flow, settings-change handling, stale-grant handling, wrong-output rejection,
  and status reporting.
- `crates/overglot-app/src/settings_ui/{mod,pages}.rs`: permission state,
  monitor-change feedback, command-result handling, and permission refresh.
- `crates/overglot-capture/src/portal.rs` and `crates/overglot-core/src/capture.rs`:
  bounded token restores, stale-token classification, and cleanup of a timed-out
  portal attempt.
- `crates/overglot-settings/src/control.rs`: if needed, a structured status or
  grant-state reply for the settings window.
- Docs: `docs/capture.md`, `docs/settings.md`, `docs/usage.md`, and the capture
  section of `README.md`.
- Compatibility: the config schema and `capture.output` semantics stay the same;
  old restore tokens remain readable but may be cleared when the monitor changes
  or the restore times out.
