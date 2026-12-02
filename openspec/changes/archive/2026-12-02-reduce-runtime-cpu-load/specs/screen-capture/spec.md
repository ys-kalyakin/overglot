# Spec Delta

## ADDED Requirements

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

## MODIFIED Requirements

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
