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
The system SHALL let the user select a non-empty rectangular subtitle region directly on the live game output through the on-screen picker, without requiring an active capture session or portal permission, and SHALL let the user exclude edge-attached rectangular cutouts from that region. It SHALL persist the region and its cutouts relative to the captured monitor so they apply after restart and after the monitor resolution changes.

#### Scenario: First region selection
- **WHEN** the user opens the on-screen picker over the live game and confirms a rectangle and any cutouts
- **THEN** the region and cutouts are saved and used for subsequent frames

#### Scenario: Selection without capture
- **WHEN** the user selects a region before granting capture permission or while capture is stopped
- **THEN** the region is saved and becomes effective when capture starts

#### Scenario: Resolution change
- **WHEN** the selected monitor changes resolution or scale
- **THEN** the saved region and cutouts map proportionally onto the new frame and remain within the monitor bounds

#### Scenario: Invalid region
- **WHEN** the selected rectangle is empty, smaller than the minimum supported size, or outside the output, or a cutout is outside the rectangle or detached from its edges
- **THEN** the system rejects it with an explanatory message and keeps the previous valid region

### Requirement: Cutout masking

The capture crop SHALL keep the base region's pixel dimensions and SHALL fill every pixel covered by a cutout with transparent black before the frame is delivered to OCR. Pixels outside all cutouts SHALL remain unchanged.

#### Scenario: Cutout pixels masked

- **WHEN** a frame is cropped for a region with a cutout
- **THEN** pixels covered by the cutout are transparent black and the other pixels keep the captured content

#### Scenario: Frame dimensions unchanged

- **WHEN** cutouts are present
- **THEN** the cropped frame keeps the dimensions of the base region

#### Scenario: Multiple cutouts masked

- **WHEN** the region has several cutouts
- **THEN** every covered pixel is masked and no unmasked pixel is altered

#### Scenario: OCR does not process excluded content

- **WHEN** a fixed HUD element lies inside a cutout
- **THEN** OCR receives black pixels for that element instead of its visible content

### Requirement: Capture pipeline requests only the selected region
The capture backend SHALL crop to the selected subtitle region inside the frame producer, before color conversion and frame delivery, and SHALL deliver frames whose pixel dimensions equal the base region's pixel rectangle. It SHALL use the same rounding as the full-frame crop so cutouts, OCR geometry, and overlay mapping keep their current behavior.

#### Scenario: Source-side crop matches the region
- **WHEN** capture starts with a valid subtitle region
- **THEN** the frame producer receives integer crop bounds for that region and delivers frames with the base region's width and height

#### Scenario: Cropped and full-frame paths agree
- **WHEN** the same region and cutouts are prepared from a full monitor frame and from a source-cropped frame
- **THEN** both paths cover the same region, mask the same cutout pixels, and produce the same frame dimensions

#### Scenario: Region change while capturing
- **WHEN** the user confirms a different subtitle region while capture is active
- **THEN** capture restarts with the new crop bounds and subsequent frames have the new region's dimensions

#### Scenario: Mapping stays in monitor coordinates
- **WHEN** frames arrive with region-sized dimensions
- **THEN** overlay placement still uses the full stream geometry and the configured region origin, and stays aligned with the captured content

### Requirement: Bounded frame delivery
The system SHALL deliver frames of the selected region at a configurable sampling rate between 1 and 10 frames per second, defaulting to 4, and SHALL drop stale frames instead of queueing them without bound when processing is slower than sampling. OCR lock or backoff SHALL NOT reduce the configured frame delivery rate.

#### Scenario: Slow consumer
- **WHEN** OCR or translation takes longer than the sampling interval
- **THEN** intermediate frames are dropped and only the most recent frame is processed

#### Scenario: Invalid sampling rate
- **WHEN** the configured sampling rate is outside the supported range
- **THEN** the system rejects the value and keeps the last valid rate

#### Scenario: OCR is backed off
- **WHEN** OCR is locked or backed off to a longer probe interval
- **THEN** frames are still delivered at the configured sampling rate and the change gate observes each forwarded frame

### Requirement: Coordinate mapping
The system SHALL map capture buffer coordinates to output coordinates so that the overlay can be placed next to, over, or at an arbitrary position on the captured output under fractional scaling and multi-monitor layouts. If the mapping cannot be determined, it SHALL report a calibration error and SHALL NOT draw a misaligned overlay.

#### Scenario: Fractional scaling
- **WHEN** the monitor uses a fractional scale factor
- **THEN** the overlay uses the mapped logical region for its placement and stays aligned with the captured content

#### Scenario: Adjacent placement
- **WHEN** the placement mode is `below` or `above`
- **THEN** the overlay strip is placed adjacent to the captured region without overlapping it

#### Scenario: Overlapping placement
- **WHEN** the placement mode is `overlay` or `manual` and the panel intersects the captured region
- **THEN** the overlay is aligned to the mapped logical region and the OCR stream contains only game content, never the translation text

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
Every explicit capture request SHALL produce an observable result: a new portal request, an authoritative "already active" for a healthy matching session, or a specific error. The system SHALL NOT return silently because a start or session exists. A superseded start SHALL be cancelled and replaced. An ended, wrong-output, or silent session SHALL be stopped, its stale grant cleared, and a fresh portal request started without the stale token.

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

### Requirement: Fresh portal connection per capture attempt
The system SHALL create a dedicated D-Bus session connection and ScreenCast proxy for every portal capture attempt. It SHALL NOT reuse a process-global portal connection across attempts, and a later reconnect SHALL be able to start even after an earlier portal thread has exited.

#### Scenario: Reconnect after stream loss
- **WHEN** a capture session ends and the user requests capture again with a valid restore token
- **THEN** the new attempt uses a fresh D-Bus connection and starts without hanging or requiring an application restart

#### Scenario: Second session in the same process
- **WHEN** two portal capture sessions are started sequentially in one process
- **THEN** both sessions open, deliver frames, and close independently

#### Scenario: Connection setup failure
- **WHEN** the session bus cannot be reached while setting up a portal attempt
- **THEN** the attempt returns an actionable error and a later request can retry

### Requirement: Bounded cancellable portal setup
Portal connection creation, proxy construction, and session creation SHALL be bounded by a setup deadline of at most 10 seconds and SHALL observe attempt cancellation. A setup timeout or cancellation SHALL end the attempt without blocking the runtime thread or leaking a portal thread into later attempts.

#### Scenario: Portal is unresponsive during setup
- **WHEN** the portal does not answer connection or session setup
- **THEN** the attempt ends with an error within the setup deadline and the next request can start cleanly

#### Scenario: Attempt is superseded
- **WHEN** the user requests capture again while an earlier setup is still pending
- **THEN** the earlier setup is cancelled, its portal thread exits, and only the new attempt proceeds

#### Scenario: Runtime stays responsive
- **WHEN** a portal setup hangs or is cancelled
- **THEN** the runtime thread continues processing commands and does not block on joining an unresponsive portal thread
