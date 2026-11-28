# Spec Delta

## MODIFIED Requirements

### Requirement: Monitor switching requires a fresh capture grant
The system SHALL treat a change to a different explicit game monitor as a new capture target. On such a change it SHALL stop the active capture session, stop OCR and translation, hide the overlay, clear the stored capture grant, and require a new portal consent. It SHALL NOT continue capturing or translating the previous monitor. If a start for the previous target is still in flight, the change SHALL cancel and clean it up before a request for the new target can begin.

#### Scenario: Monitor changed while capturing
- **WHEN** the user selects a different explicit game monitor while capture is active
- **THEN** the current portal session stops, OCR and translation stop, the overlay is hidden, the stored grant is cleared, and the status says that a new capture grant is required

#### Scenario: Monitor changed while capture is idle
- **WHEN** the user selects a different explicit game monitor while capture is stopped and a stored grant exists
- **THEN** the stored grant is cleared and capture does not start automatically, so the next explicit request opens the system dialog

#### Scenario: Monitor changed while a start is pending
- **WHEN** the user selects a different explicit game monitor while a portal start for the previous target is still waiting or restoring
- **THEN** the previous attempt is cancelled and closed, the stored grant is cleared, and no dialog or restore request for the previous target remains for the next attempt to collide with

#### Scenario: Same monitor selected
- **WHEN** the user selects the monitor that is already configured and captured
- **THEN** the active session and the stored grant are kept unchanged

#### Scenario: Automatic monitor selected
- **WHEN** the user changes the configured monitor to automatic while capture is active
- **THEN** the active session and its grant are kept, because automatic mode accepts the output the portal is already capturing

### Requirement: Capture requests never fail silently
Every explicit capture request SHALL produce an observable result: start a new portal request, report that the configured monitor is already being captured by a healthy session, or report a specific error. The system SHALL NOT return silently because a start or session exists. A start that is in flight for a superseded attempt SHALL be cancelled and replaced. A session that has ended, captures a different output than the configured monitor, or has stopped delivering frames SHALL NOT count as already active; the system SHALL stop it, clear the stale grant, and start a fresh portal request without the stale token so the system dialog appears.

#### Scenario: Request while capturing the configured monitor
- **WHEN** the user requests capture while a healthy session is already capturing the configured monitor
- **THEN** no new portal dialog is opened and the status reports that capture is already active on that monitor

#### Scenario: Request after a monitor change
- **WHEN** the user requests capture after selecting a different game monitor
- **THEN** the old session is stopped, the request does not reuse the previous monitor's token, and the system capture dialog opens for the new selection

#### Scenario: Request while a start is in progress
- **WHEN** the user requests capture again before an earlier start has completed or while its dialog has been abandoned
- **THEN** the earlier attempt is cancelled and exactly one fresh portal request starts without the stale token, so the request never ends as a silent no-op

#### Scenario: Request while the session is silent
- **WHEN** the user requests capture while a source object exists but the session has delivered no frame within the liveness deadline
- **THEN** the silent session is stopped instead of reported as already active, the stale grant is cleared, and a fresh system capture dialog opens

#### Scenario: Request while the session captures another output
- **WHEN** the user requests capture while the active stream belongs to a different output than the configured monitor
- **THEN** the old session is stopped, the stale grant is cleared, and a fresh portal request opens without the previous token

## ADDED Requirements

### Requirement: Capture start cancellation
An explicit capture request, a monitor change, or a grant reset SHALL invalidate any capture start that is still in flight. An invalidated attempt SHALL close or stop its portal session, SHALL NOT leave a pending dialog or restore request behind, and SHALL NOT apply its token, output, or frames to the current target.

#### Scenario: Superseded start is cleaned up
- **WHEN** a capture start is superseded by a new request or a monitor change
- **THEN** the superseded attempt is cancelled, its portal session is closed, and its late result is discarded without changing the current capture state

#### Scenario: No stale dialog blocks the next request
- **WHEN** the user requests capture after a superseded attempt was cancelled
- **THEN** the portal receives one current request and the system dialog appears instead of an old dialog or restore request handling the attempt

#### Scenario: Cancellation clears the starting state
- **WHEN** a capture start is cancelled before the portal responds
- **THEN** the runtime no longer reports a start as in progress, and the next explicit request starts a new attempt

### Requirement: Capture liveness is bounded
A capture start SHALL be treated as failed when it produces no stream within a bounded deadline. An active capture session SHALL be treated as stale when it delivers no frame within a bounded deadline even without an end-of-stream signal. On either event the system SHALL stop the attempt or session, stop OCR and translation, hide the overlay, clear the stored grant, and report an actionable status.

#### Scenario: Start produces no stream
- **WHEN** the portal accepts a start but no frame or stream end arrives within the start deadline
- **THEN** the attempt is stopped, the stored grant is cleared, and the status tells the user to grant capture again

#### Scenario: Active session goes silent
- **WHEN** an active session stops delivering frames for the liveness deadline without reporting stream end
- **THEN** the session is stopped, the pipeline and overlay stop, the stored grant is cleared, and the status reports that capture was lost

#### Scenario: Healthy session is kept
- **WHEN** frames arrive within the liveness deadline
- **THEN** the session and its grant are kept without a reset

#### Scenario: Retry after a silent session
- **WHEN** the user requests capture after a silent session was stopped
- **THEN** the request starts without the stale token and the system capture dialog opens
