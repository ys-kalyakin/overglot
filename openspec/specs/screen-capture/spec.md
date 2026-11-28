# screen-capture Specification

## Purpose

Captures the selected monitor through the desktop capture portal, delivers frames of the chosen subtitle region, and keeps region geometry valid across resolution, scale, and session changes.

## Requirements

### Requirement: Monitor capture with explicit consent
The system SHALL capture a monitor only through the desktop capture portal after the user grants permission in the system dialog. It SHALL persist the grant when the portal supports persistence and SHALL start no capture when permission is denied or revoked.

#### Scenario: Permission granted
- **WHEN** the user selects a monitor in the system capture dialog and confirms
- **THEN** the system starts receiving frames from that monitor and reports the capture session as active

#### Scenario: Permission denied
- **WHEN** the user dismisses or denies the system capture dialog
- **THEN** no frames are received, the pipeline does not start, and the settings UI explains how to request capture again

#### Scenario: Permission revoked
- **WHEN** the capture session is revoked or ends while the application is running
- **THEN** capture stops, the overlay is hidden, and the error names the lost session without crashing the application

### Requirement: Subtitle region selection
The system SHALL let the user select a non-empty rectangular subtitle region directly on the live game output through the on-screen picker, without requiring an active capture session or portal permission, and SHALL persist that region relative to the captured monitor so it applies after restart and after the monitor resolution changes.

#### Scenario: First region selection
- **WHEN** the user opens the on-screen picker over the live game and confirms a rectangle
- **THEN** the region is saved and used for subsequent frames

#### Scenario: Selection without capture
- **WHEN** the user selects a region before granting capture permission or while capture is stopped
- **THEN** the region is saved and becomes effective when capture starts

#### Scenario: Resolution change
- **WHEN** the selected monitor changes resolution or scale
- **THEN** the saved region maps proportionally onto the new frame and remains within the monitor bounds

#### Scenario: Invalid region
- **WHEN** the selected rectangle is empty, smaller than the minimum supported size, or outside the output
- **THEN** the system rejects it with an explanatory message and keeps the previous valid region

### Requirement: Bounded frame delivery
The system SHALL deliver frames of the selected region at a configurable sampling rate between 1 and 10 frames per second, defaulting to 4, and SHALL drop stale frames instead of queueing them without bound when processing is slower than sampling.

#### Scenario: Slow consumer
- **WHEN** OCR or translation takes longer than the sampling interval
- **THEN** intermediate frames are dropped and only the most recent frame is processed

#### Scenario: Invalid sampling rate
- **WHEN** the configured sampling rate is outside the supported range
- **THEN** the system rejects the value and keeps the last valid rate

### Requirement: Coordinate mapping
The system SHALL map capture buffer coordinates to output coordinates so that the overlay can be placed next to the captured region under fractional scaling and multi-monitor layouts. If the mapping cannot be determined, it SHALL report a calibration error and SHALL NOT draw a misaligned overlay.

#### Scenario: Fractional scaling
- **WHEN** the monitor uses a fractional scale factor
- **THEN** the overlay strip is placed adjacent to the captured region without overlapping it

#### Scenario: Unknown mapping
- **WHEN** the system cannot relate the capture stream geometry to an output
- **THEN** it reports a calibration error, disables the overlay, and keeps capture available for diagnostics

### Requirement: Capture session lifecycle
The system SHALL detect stream termination, monitor disconnection, and portal session invalidation, and on these events it SHALL stop OCR and translation for that stream, hide the overlay, and offer reconnection without restarting the application.

#### Scenario: Monitor disconnected
- **WHEN** the captured monitor is disconnected during play
- **THEN** the pipeline stops, the overlay is hidden, and the status reports the lost monitor

#### Scenario: Reconnection
- **WHEN** a valid capture session becomes available again
- **THEN** the user can resume capture from the application and the pipeline restarts without relaunching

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
