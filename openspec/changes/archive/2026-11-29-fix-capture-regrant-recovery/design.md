# Design

## Context

See `proposal.md` for motivation and the delta specs for required behavior.
The current runtime has one `capture_starting` flag, one `capture_generation`,
one optional `FrameSource`, and a `request_capture` decision table that
deliberately no-ops when a start is in flight or a source exists. A start is a
thread running `PortalBackend::start`; the portal opener has its own timeout
but an abandoned attempt is not cancellable and its thread can outlive the
runtime's decision. The settings window is a separate process and receives only
an optimistic `ControlReply::Ok` for `Capture`; its status poller updates shared
strings without notifying egui to repaint.

`capture_output` currently records the *requested* connector at start time, and
`active_capture_output` prefers it over the portal's reported mapping. A
session that is alive but has delivered no frames is therefore indistinguishable
from a healthy session for every request decision.

## Goals / Non-Goals

**Goals:**

- Make an explicit capture request a replacement operation that always ends in a
  new attempt, an authoritative "already active", or a specific error.
- Make starts cancellable and make abandoned attempts unable to affect later
  attempts.
- Detect starts and sessions that stop making progress, without requiring an
  EOS signal or an application restart.
- Make the settings action consume the runtime outcome and refresh itself
  without user input.

**Non-Goals:**

- Selecting a monitor programmatically. The portal dialog remains the only way
  to choose an output.
- Keeping an old stream alive while a replacement is negotiated. A replacement
  stops the old session first.
- Automatic retry loops. Watchdogs clear state and expose one retry action; they
  do not reopen dialogs on their own.
- Changing the config schema, portal mode, or the region picker.

## Decisions

### D1. Explicit requests use a replacement decision table

Keep `start_capture` (automatic, idempotent) separate from `request_capture`
(explicit, authoritative). `request_capture` returns a `CaptureOutcome` and
uses these rules:

| State | Healthy for configured target? | Action |
|---|---|---|
| `capture_starting` | any | cancel the attempt, then start fresh without a token |
| source exists, ended | any | stop, clear grant, start fresh |
| source exists, output matches, recent frame | yes | report `AlreadyActive`, keep session |
| source exists, output differs | no | stop, clear grant, start fresh |
| source exists, no recent frame | no | stop, clear grant, start fresh |
| no source, valid matching token | n/a | start with token |
| no source, otherwise | n/a | start fresh without token |

`capture_starting` is no longer a reason to return without a new attempt. This
is the direct fix for the reported "button does nothing" state: a repeated
explicit request supersedes the stuck attempt instead of reporting
"Starting capture".

The decision table remains a pure helper for unit tests, but it takes a small
`CaptureSnapshot` (configured output, actual output, start age, last frame age,
token validity) instead of separate booleans.

Alternative considered: keep the old no-op while a start is in flight and only
add a longer timeout. Rejected: the user can wait for the whole portal deadline
with no feedback or way to force recovery, which preserves the bug.

### D2. Starts are cancellable and generation-scoped

Introduce a `CaptureCancel` handle owned by the capture crate:

- an atomic cancelled flag plus a tokio `Notify`;
- `cancel()` is callable from the runtime's std threads;
- the portal thread selects between `open_portal_session` and `cancelled()`;
- on cancellation it closes the portal session with the existing short close
  timeout and reports a cancellation error.

`Runtime` stores `capture_cancel: Option<CaptureCancel>` and
`capture_attempt_started_at` alongside `capture_starting`. Cancelling:

1. increments `capture_generation`;
2. calls `CaptureCancel::cancel()`;
3. clears `capture_starting` and the attempt timestamp;
4. leaves the old thread to finish and send a result that is ignored by the
   existing generation check.

`PortalBackend` gets an inherent `start_cancellable(request, cancel)` used by
the runtime; the existing `CaptureBackend::start` delegates with a never-cancel
handle so tests and other backends keep the current interface. The portal
opener's outer receive path must also join the portal thread on timeout and
cancellation so no abandoned request survives. The existing inner deadline and
session-close cleanup stay in place.

Alternative considered: only set `capture_starting = false` and start a second
attempt while the first thread is still blocked. Rejected: KDE can serialize or
hide a second dialog behind the first, which is exactly the collision the
reported bug exhibits.

### D3. Capture liveness is enforced by the runtime

Add `capture_last_frame_at: Option<Instant>` and
`capture_first_frame_deadline` / session stall tracking. `poll_capture` updates
`capture_last_frame_at` whenever any frame is taken from the source, including
when the picker is active or the pipeline is paused. A new
`check_capture_liveness` step in the runtime loop:

- while `capture_starting`, cancels an attempt that exceeds a safety deadline
  derived from the portal's start deadline plus a grace period (the portal
  already bounds normal dialog/restore waits; this only catches a lost result);
- after a session starts, requires the first frame within
  `FIRST_FRAME_DEADLINE` (about 10 seconds);
- after frames begin, treats a gap longer than `STALL_DEADLINE` (about 10
  seconds) as a stale session.

On a liveness failure the runtime calls the existing stop path (pipeline
`SourceEnded`, destroy overlay, drop source/backend), clears the restore token
and `capture_granted`, and sets an actionable error such as
`Capture stream from DP-1 stopped delivering frames; grant capture again`.
The next explicit request therefore opens a dialog without a token.

Alternative considered: rely only on `FrameSource::is_ended()`. Rejected: a
PipeWire session can stay alive while no buffers arrive; this is the silent
state that makes the current button look dead.

### D4. Actual output wins over the requested output

Store the requested connector separately from the observed output:

- `capture_requested_output`: config target at attempt start;
- `capture_output`: `capture_info.mapping()` when available, otherwise the
  requested output as a fallback;
- `last_capture_output`: the most recent observed (or fallback) output.

`active_capture_output` reads `capture_output`, not the requested connector.
The "already active" check requires a non-ended source, a recent frame, and
either an Auto configuration or an observed output equal to the configured one.
If the portal omitted mapping, the requested output is the only available
identity, but the frame liveness check still guards the session.

Alternative considered: keep the requested output and rely on calibration.
Rejected: the requested value is not evidence of what the portal captured, so a
stale token can make the runtime report the new monitor active while the old
monitor is on screen.

### D5. Control replies carry the capture outcome

Route `ControlCommand::Capture` through the existing synchronous control path
(used today by `Profile`). Add `CaptureReply` to `overglot-settings::control`
with `Started`, `StartedWithToken`, `AlreadyActive`, and `Error(String)`
variants, encoded as `capture:<variant>`. The runtime replies only after
`request_capture` reaches a decision, so the settings window no longer treats
"the command was queued" as "capture started".

Because a replacement may stop a portal session before starting, the client
read timeout for this command is raised to 10 seconds (the server stays
responsive with its existing write timeout). Other commands keep the 2-second
timeout. `overglot capture` accepts the new reply and prints the outcome.

Alternative considered: keep `Ok` and infer the outcome from the next status
poll. Rejected: that keeps the UI's optimistic "waiting for a dialog" message
in exactly the cases where the runtime refused to start, which the specs now
forbid.

### D6. Settings refreshes actively and reports the real state

- When a monitor selection saves and the previous explicit target was
  different, immediately set `capture_granted = false`,
  `grant_renewal_pending = true`, and a "needs new permission" status before
  sending `SettingsChanged`. Selecting Auto or the same connector does not
  clear the optimistic state.
- `request_capture_with_feedback` stores the returned `CaptureReply` and maps
  it to Russian text: started / already active / needs grant / runtime error.
  On a control error it reports the connection failure and does not claim a
  dialog is pending.
- While the window has a running runtime (`controls_enabled`), request a
  repaint every 500 ms so the status poller and the 750 ms grant refresh are
  reflected without mouse movement. Stop the extra repaint loop when the
  window is standalone.
- Add a short debounce: a second press within 500 ms is ignored; after that the
  runtime replacement semantics apply.

Alternative considered: only repaint on click and rely on the user moving the
mouse. Rejected: the status can remain visually stale after the system dialog
closes, which is part of the "nothing happened" report.

### D7. Status wording and diagnostics

Use distinct status texts for `Replacing capture`, `Waiting for the system
dialog`, `Already active on <monitor>`, and watchdog failures. Log the decision
table inputs and outcome at info level, and the cancellation reason at warn
level. This keeps the CLI/tray status truthful and makes the manual KDE check
diagnosable from the journal.

## Risks / Trade-offs

- **Cancelling a portal dialog may flash or close a dialog the user already
  answered** -> The cancellation is generation-scoped and closes only that
  attempt's session; a late answer is discarded and the replacement request
  opens a fresh dialog.
- **Liveness false positive during suspend, screen lock, or a compositor
  hiccup** -> Use a 10-second deadline, reset the deadline whenever any frame
  arrives, and clear the grant so recovery needs one dialog rather than a
  restart. Document the behavior in troubleshooting.
- **Synchronous capture reply can race the 2-second control timeout** -> Give
  only `Capture` a 10-second client timeout; stop the old session before
  replying if cleanup is the slow part, and return an error if the runtime
  cannot finish.
- **Repeated explicit requests can create dialog churn** -> UI debounce plus
  replacement cancellation; all but the newest generation are ignored.
- **Wrong-output detection still falls back to the requested connector when
  the portal omits mapping** -> Liveness and calibration still protect against a
  silent stream; a missing mapping cannot be resolved without a portal API
  change.
- **Clearing the token after every silent session forces a dialog** -> This is
  intentional: a silent session cannot prove the grant still applies, and the
  spec requires one-press recovery.

## Migration Plan

No configuration or protocol data migration. An existing restore token remains
valid until the target changes, a start fails, or liveness clears it. Rolling
back leaves the same config readable; a stale token simply produces one new
grant dialog. No background threads or portal sessions are persisted across
restarts.

## Open Questions

None.
