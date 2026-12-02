# Spec Delta

## ADDED Requirements

### Requirement: Adaptive recognition scheduling
OCR SHALL schedule recognition from subtitle activity rather than at the capture rate. It SHALL dispatch when the subtitle band changes, SHALL lock while recognized text is stable, and SHALL back off to a bounded probe interval while no text is present. A queued frame that is no longer the most recent SHALL be dropped instead of running OCR on stale content.

#### Scenario: Stable text
- **WHEN** consecutive recognition passes return the same text and the subtitle band stops changing
- **THEN** OCR stops running until the band changes or sub-threshold band motion makes a stable-text probe due

#### Scenario: New line during lock
- **WHEN** the subtitle band changes while OCR is locked on stable text
- **THEN** OCR runs on the newest frame and any older queued frame is discarded

#### Scenario: No text backoff
- **WHEN** consecutive recognition passes return no text
- **THEN** OCR probes at most once per second instead of running at the capture rate

#### Scenario: Background motion
- **WHEN** the game animates outside the current subtitle band and the recognized text is stable
- **THEN** no OCR pass is dispatched

#### Scenario: Recognition in flight
- **WHEN** a recognition pass is running and newer frames arrive
- **THEN** at most the newest frame is kept for the next pass and the pipeline does not immediately re-dispatch the frame that just completed

#### Scenario: Continuous band changes
- **WHEN** the subtitle band changes on every captured frame
- **THEN** OCR runs at most one pass at a time and never faster than one capture interval

### Requirement: Subtitle band focus
The change gate SHALL compare a horizontal band occupied by the last recognized blocks plus one line-height of margin, and SHALL NOT treat motion outside that band as a subtitle change. When no blocks are available, the gate SHALL compare the whole subtitle region.

#### Scenario: Animated background under stable text
- **WHEN** the last recognized line stays in place while the background moves outside its band
- **THEN** the gate reports no subtitle change

#### Scenario: New line in the same band
- **WHEN** a new subtitle line replaces the previous line inside the band
- **THEN** the gate reports a subtitle change and releases the lock

#### Scenario: Two-line subtitle growth
- **WHEN** a one-line subtitle grows to two lines
- **THEN** the one-line margin covers the new line and the gate reports the change

#### Scenario: No previous blocks
- **WHEN** no recognized blocks are available, including after a no-text result
- **THEN** the gate compares the whole subtitle region

### Requirement: Detector input limit
OCR SHALL accept a configured long-side limit for the detector input, defaulting to 960 pixels. A lower limit SHALL be used only when the Japanese and English fixture corpus keeps the same accepted text and block coverage. An invalid value SHALL be rejected and the previous value kept.

#### Scenario: Default detector limit
- **WHEN** no detector limit is configured
- **THEN** OCR uses 960 pixels for the detector's long side

#### Scenario: Reduced limit is quality-gated
- **WHEN** a lower limit such as 736 or 640 is proposed
- **THEN** it is adopted only if every fixture in the Japanese and English corpus keeps its accepted text and block coverage

#### Scenario: Quality regression
- **WHEN** a lower limit drops accepted text or block coverage on any fixture
- **THEN** the default remains 960 and the lower value is not enabled

#### Scenario: Invalid limit
- **WHEN** the configured limit is zero or outside the supported range
- **THEN** the system rejects it and keeps the previous valid limit
