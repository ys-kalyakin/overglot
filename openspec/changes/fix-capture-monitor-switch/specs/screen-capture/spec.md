# Spec Delta

## ADDED Requirements

### Requirement: Monitor switching requires a fresh capture grant

The system SHALL treat a change to a different explicit game monitor as a new capture target. On such a change it SHALL stop the active capture session, stop OCR and translation, hide the overlay, clear the stored capture grant, and require a new portal consent. It SHALL NOT continue capturing or translating the previous monitor.

#### Scenario: Monitor changed while capturing

- **WHEN** the user selects a different explicit game monitor while capture is active
- **THEN** the current portal session stops, OCR and translation stop, the overlay is hidden, the stored grant is cleared, and the status says that a new capture grant is required

#### Scenario: Monitor changed while capture is idle

- **WHEN** the user selects a different explicit game monitor while capture is stopped and a stored grant exists
- **THEN** the stored grant is cleared and capture does not start automatically, so the next explicit request opens the system dialog

#### Scenario: Same monitor selected

- **WHEN** the user selects the monitor that is already configured and captured
- **THEN** the active session and the stored grant are kept unchanged

#### Scenario: Automatic monitor selected

- **WHEN** the user changes the configured monitor to automatic while capture is active
- **THEN** the active session and its grant are kept, because automatic mode accepts the output the portal is already capturing

### Requirement: Capture requests never fail silently

Every explicit capture request SHALL produce an observable result: start a new portal request, report that the configured monitor is already being captured, or report a specific error. The system SHALL NOT return silently because a session already exists. When the configured monitor differs from the active stream, the system SHALL stop the old session and start a fresh portal request without the stale token so the system dialog appears.

#### Scenario: Request while capturing the configured monitor

- **WHEN** the user requests capture while the configured monitor is already being captured
- **THEN** no new portal dialog is opened and the status reports that capture is already active on that monitor

#### Scenario: Request after a monitor change

- **WHEN** the user requests capture after selecting a different game monitor
- **THEN** the old session is stopped, the request does not reuse the previous monitor's token, and the system capture dialog opens for the new selection

#### Scenario: Request while a start is in progress

- **WHEN** the user requests capture again before the previous start has completed
- **THEN** only one portal request is active and the status reports that capture is starting

### Requirement: Stale capture grants are bounded and cleared

The system SHALL bound an attempt that restores a saved portal grant and SHALL treat a restore that produces no stream within the timeout as stale. It SHALL clear the stored grant, end the attempt without leaving a pending portal request or dialog, and report that a new grant is required. It SHALL NOT wait indefinitely or retry in a loop.

#### Scenario: Token restore times out

- **WHEN** a capture start that uses a stored token produces no stream within the restore timeout
- **THEN** the attempt ends, the stored token is cleared, and the status tells the user to grant capture again

#### Scenario: Next request after a stale grant

- **WHEN** the user requests capture after a stale grant was cleared
- **THEN** the request starts without a token and the system capture dialog opens

#### Scenario: Token rejected or dialog dismissed

- **WHEN** the portal rejects the stored token or the user dismisses the system dialog
- **THEN** capture stays stopped, the token is not applied again, and the status explains how to request capture again

#### Scenario: Timed-out attempt is cleaned up

- **WHEN** a portal start attempt times out
- **THEN** its session and pending request are closed and no background portal request remains for a later attempt to collide with

### Requirement: Captured output must match the configured monitor

When a game monitor is configured and the portal reports which output it captured, the system SHALL verify that the reported output matches the configured monitor. On a mismatch it SHALL stop the session, clear the grant, and report which monitor was captured instead of using the stream.

#### Scenario: Portal restores the previous monitor

- **WHEN** the portal returns a stream for an output different from the configured game monitor
- **THEN** the session stops, the grant is cleared, and the status names both the captured and the configured monitor

#### Scenario: Portal reports no mapping

- **WHEN** the portal stream has no output mapping
- **THEN** the existing size-based calibration is used and the stream is not rejected solely because the mapping is absent

#### Scenario: Automatic monitor accepts the portal output

- **WHEN** no explicit game monitor is configured
- **THEN** the portal output is accepted without a monitor-match check
