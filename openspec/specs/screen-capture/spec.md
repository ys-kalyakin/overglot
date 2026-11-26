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
