# Design

## Context

See `proposal.md` for motivation. The current implementation has four relevant
properties:

- `capture.output` is a global config value used by calibration and the region
  picker. The portal dialog alone chooses the captured monitor.
- `Runtime::start_capture` returns immediately when `capture` or
  `capture_starting` is set. It is the only path behind `ControlCommand::Capture`.
- `Runtime::on_settings_changed` treats only `capture.fps` and
  `capture.backend` as capture changes. A new `capture.output` neither stops the
  session nor touches `capture.restore_token`.
- `overglot-capture` passes a stored token to `SelectSources` and waits up to
  120 seconds for the portal thread. On timeout it returns a generic
  `CaptureError::Unavailable` and leaves the portal thread running.

The runtime already uses `capture_granted` plus the persisted token to decide
whether setup is complete. `ensure_ready` starts capture automatically only when
setup is complete; an incomplete setup suppresses automatic capture. The
settings window is a separate process and observes runtime state through the
control socket and the status poller.

## Goals / Non-Goals

**Goals:**

- Make every explicit capture request do something observable.
- Make a monitor change invalidate the old grant and stop the old stream before
  any new capture is attempted.
- Recover from stale grants quickly and without a restart.
- Reject a stream from the wrong monitor before OCR or translation sees it.
- Keep the config schema and the existing portal/calibration architecture.

**Non-Goals:**

- Selecting a monitor programmatically through the portal. The portal API has no
  monitor-selection parameter; only the system dialog can choose the output.
- Multiple simultaneous capture sessions or simultaneous monitor capture.
- Per-profile capture monitors.
- Automatic grant loops or silently reusing a stale token.
- Changing the region picker, overlay, OCR, or translation pipelines.

## Decisions

### D1. A monitor change is an explicit capture reset

When `on_settings_changed` sees a target change, it performs a full capture
reset instead of waiting for the next request:

- stop and drop the current `FrameSource`/`PortalBackend`;
- stop the pipeline through `SourceEnded` (or the existing idle-stop path) and
  hide the overlay;
- clear `capture.restore_token`, set `capture_granted = false`, and clear
  `capture_info`, `mapping`, and calibration error;
- set an actionable status such as "Game monitor changed: grant capture again".

A target change is defined as:

| Previous | New | Active capture | Result |
|---|---|---|---|
| `Some(X)` | `Some(X)` | any | keep session and grant |
| `Some(X)` | `Some(Y)`, `X != Y` | any | reset |
| `None` | `Some(X)` | mapping is `X` | keep |
| `None` | `Some(X)` | no capture or mapping differs | reset |
| any | `None` (Auto) | any | keep; Auto accepts the portal output |

This makes the selected monitor authoritative. Because `capture_granted` becomes
false, `setup_facts` is incomplete and `ensure_ready` will not auto-start a new
capture. The user must press **Запросить захват**, which matches the chosen UX.

Alternative considered: keep the old session until the button is pressed.
Rejected: the overlay and OCR keep working from a monitor the user has already
moved away from, and the stale grant remains easy to reuse by accident.

### D2. Capture requests use an explicit decision table

Replace the early return in `start_capture` with a small pure decision helper so
the behavior is testable without a portal:

```text
capture_plan(
    configured_output,
    active_output,       // output recorded when the session started
    capture_starting,
    capture_present,
    has_token,
) -> Keep / AlreadyActive / StartFresh / StartWithToken
```

Rules:

- `capture_starting` -> `AlreadyActive`-style status "Capture is starting"; do
  not create a second portal request.
- `capture_present` and the configured output matches the active output (or is
  Auto) -> status "Capture is already active on X"; keep the session and token.
- `capture_present` and the target differs -> stop the session, clear the
  grant, then `StartFresh` (no token).
- No capture and a grant is needed -> `StartFresh` (no token).
- No capture and the grant is still valid -> `StartWithToken` (normal restart).

`ControlCommand::Capture` clears the failure flag and always enters this path.
There is no silent return.

The runtime records `capture_output` (the configured connector at the time the
session started) in addition to `capture_info.mapping()`. Comparing the recorded
target avoids depending on a portal that omits `mapping_id`.

### D3. Bounded token restores with cleanup

The portal start path gets an internal deadline:

- token restore: short deadline (constant, about 30 seconds) because a valid
  token is expected to restore without user interaction;
- no token: the existing user-interaction deadline (about 120 seconds).

The deadline is applied inside the portal thread around the whole `open_portal`
future, not only around the receiver. Dropping the future closes the request and
session, so a timed-out attempt cannot leave a dialog or D-Bus request behind.
The outer `recv_timeout` remains only as a panic/safety net and is longer than
the inner deadline.

A timeout while a token was used maps to a distinct
`CaptureError::RestoreTimedOut` (or an equivalent stale-grant error). The runtime
clears the token and `capture_granted`, sets a "grant capture again" status, and
does not retry automatically. A timeout without a token maps to a permission
error explaining that the dialog did not open; the user can retry.

Alternative considered: keep the 120-second generic timeout. Rejected: the user
sees "Ожидаю системный диалог…" for two minutes while KDE is silently trying to
restore an old monitor, which is the reported failure mode.

### D4. Reject a stream from the wrong monitor

After `PortalBackend::start` returns, validate the result against the configured
monitor before returning `StartedCapture`:

- if the config names `X` and `info.mapping()` names a connector present in the
  queried outputs and it is not `X`, return `CaptureError::WrongOutput
  { captured, expected }`;
- if `mapping_id` is absent or names an output the compositor does not report,
  keep the existing size-based calibration and do not reject the stream;
- if no monitor is configured, accept the portal output.

Dropping the backend on this error closes the just-created session. The runtime
handles `WrongOutput` like a stale grant: clear the token, set
`capture_granted = false`, and report both names. This protects the pipeline from
translating the wrong screen when KDE restores an old token.

### D5. Settings window feedback and grant-state refresh

- `CommandSink::send` returns `Result<ControlReply, ControlError>`.
  `SettingsApp::send` returns the result to the capture buttons; a connection
  failure sets an inline status such as "Не удалось связаться с Overglot: …" and
  does not show the waiting-for-dialog text. Other call sites may ignore the
  result.
- The settings window treats `capture_granted` as runtime-owned state. Initialize
  it from the persisted token when the window starts. In the existing 750 ms
  profile poll, after `controller.reload()`, recompute it as
  `controller.config().capture.restore_token.is_some() || runtime is actively
  capturing`. Remove the status poller's one-way `true` write so a cleared grant
  is not re-asserted by an old status sample.
- The Capture page and setup facts read `capture_granted` instead of the stale
  draft token. The draft token is still refreshed before every save, preserving
  the existing protection against overwriting a runtime-owned token.
- After a monitor selection saves, the page immediately shows a needs-renewal
  state and sends `SettingsChanged`; the runtime reset then confirms it.
- Add a distinct starting status (for example `TrayStatus::StartingCapture`,
  labelled "Starting capture" and shown as "Запуск захвата" in settings) instead
  of reporting `Capturing` before the portal has produced a stream. This makes
  the button feedback truthful without changing the tray's attention behavior.

### D6. Test strategy

- Pure unit tests for the target-change predicate and capture decision table:
  same monitor, different monitor, Auto, no active session, token present or
  absent, start already in progress.
- Runtime tests with a fake `FrameSource`/`CaptureInfo`: changing
  `capture.output` stops the session, clears the token, hides the overlay, and
  leaves setup/capture permission incomplete; selecting the same monitor or Auto
  keeps the session.
- Runtime tests for `RestoreTokenRejected`, `RestoreTimedOut`, and
  `WrongOutput`: token cleared, no pipeline, actionable status; retry path starts
  without the token.
- Capture crate tests for deadline classification and cleanup, plus a fake
  opener that never completes to prove a timed-out attempt ends rather than
  leaving a thread.
- Settings tests for command-send failure, grant refresh after an external
  token change, the needs-renewal copy, and the starting badge.
- Manual KDE check: capture on monitor A, move the game to B, select B, verify
  the old stream stops and B's dialog opens on the next request; cancel the
  dialog and verify no automatic retry; restore B and verify OCR/overlay resume.

## Risks / Trade-offs

- **Short token deadline false positive** -> A slow but valid portal restore is
  treated as stale. The token is opportunistic and recoverable with one dialog;
  keep the deadline as a named constant and only apply it to token restores.
- **Monitor-change reset is disruptive** -> Selecting another monitor stops the
  current translation immediately. This is intentional: continuing to translate
  the old monitor would be misleading. The user can switch back, but must grant
  again because the token was cleared.
- **Wrong-output rejection depends on connector names** -> Portal and
  `wl_output` names may differ on other compositors. Only reject when the portal
  mapping matches an output known to the compositor; otherwise fall back to the
  existing calibration.
- **Settings state lag** -> Grant state is refreshed on the 750 ms poll. The
  immediate optimistic needs-renewal state covers the gap after a monitor
  selection.
- **Token clearing is a data change** -> No schema migration is needed. An old
  binary still reads the config; a missing token simply causes one consent
  dialog.

## Migration Plan

No configuration format change. On upgrade, an existing token remains usable
until a monitor change, a stale-restore timeout, or a wrong-output response
clears it. Rollback needs no data conversion; the previous binary can read the
same file and will ask for a grant if the token was cleared.

## Open Questions

None.
