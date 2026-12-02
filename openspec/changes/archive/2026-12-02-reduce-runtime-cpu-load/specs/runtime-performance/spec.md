# Spec Delta

## ADDED Requirements

### Requirement: Runtime CPU budget
On the reference machine, with the release build, the default profile, the documented reference capture rate and two OCR threads, total CPU SHALL NOT exceed 2% while subtitles are static or absent, and SHALL NOT exceed 10% during animated gameplay without subtitles or during active dialogue. The runtime process alone SHALL NOT exceed 8% in the two active scenarios. With the settings window open and idle, the settings process SHALL NOT exceed 1% and the runtime SHALL NOT exceed 2%.

#### Scenario: Static text or no text
- **WHEN** the overlay has been idle for at least 10 seconds and the subtitle content has not changed
- **THEN** the application uses at most 1.5% of one core, the capture child uses at most 0.5%, and their combined CPU is at most 2%

#### Scenario: Animated gameplay without subtitles
- **WHEN** the game renders continuous motion for 30 seconds and no subtitle text is present
- **THEN** the application uses at most 8% of one core and the application plus capture child use at most 10%

#### Scenario: Active dialogue
- **WHEN** a new subtitle line appears every 900 milliseconds for 30 seconds
- **THEN** the application uses at most 8% of one core and the application plus capture child use at most 10%

#### Scenario: Settings open
- **WHEN** the settings window is open and no operation is pending for 30 seconds
- **THEN** the settings process uses at most 1% of one core and the runtime application uses at most 2%

#### Scenario: Subtitle onset
- **WHEN** a new subtitle line appears while OCR is locked or backed off
- **THEN** the overlay shows the recognized line within 1.2 seconds at the 95th percentile

### Requirement: Adaptive OCR scheduling diagnostics
Release-build diagnostics SHALL report how many OCR passes were dispatched, skipped because recognized text was stable, skipped because no text was present, and deferred by the dispatch interval. The periodic log SHALL report the average and 95th-percentile interval between OCR dispatches and the active lock or backoff reason.

#### Scenario: Stable text is visible
- **WHEN** OCR recognizes the same text on consecutive passes and the subtitle band stops changing
- **THEN** the dispatched count stops increasing and the stable-skip count increases

#### Scenario: No text is visible
- **WHEN** OCR returns no text on consecutive passes
- **THEN** diagnostics report the no-text backoff state and the probe interval in effect

#### Scenario: Dispatch interval
- **WHEN** several OCR passes complete
- **THEN** the periodic log reports the average and 95th-percentile interval between dispatches

#### Scenario: Release availability
- **WHEN** the release binary runs with diagnostics enabled
- **THEN** the scheduling counts and intervals are present in the periodic log

### Requirement: Capture responsiveness during adaptive OCR
While OCR is locked, backed off, or in flight, capture SHALL continue at the configured frame rate and every forwarded frame SHALL be observed by the change gate. A change inside the subtitle band SHALL dispatch OCR without waiting for the current OCR probe interval. Capture SHALL NOT be slowed to the OCR probe interval.

#### Scenario: New line during deep lock
- **WHEN** the pipeline is locked on static text with a long OCR probe interval and a new subtitle line appears
- **THEN** the next captured frame observes the band change and dispatches OCR immediately, without waiting for the band to settle or for the OCR probe interval

#### Scenario: Background motion during lock
- **WHEN** the game animates outside the current subtitle band while the recognized text is stable
- **THEN** capture continues normally and no OCR pass is dispatched

#### Scenario: Slow recognition
- **WHEN** an OCR pass takes longer than one capture interval
- **THEN** capture keeps sampling and the pipeline processes the most recent frame after the pass completes

## MODIFIED Requirements

### Requirement: Reference scenarios and baseline
The project SHALL define reference load scenarios for paused, static capture, animated gameplay without subtitles, active dialogue, and settings open, and SHALL record a baseline for each in both language editions of the performance guide. The record SHALL name the machine, build profile, capture rate, region, and OCR threads. An optimization SHALL report before and after numbers for the same scenario, including the capture child.

#### Scenario: Baseline is published
- **WHEN** a reader opens the performance page
- **THEN** both language editions show the reference machine, scenario table, and measurement commands

#### Scenario: Animated gameplay without subtitles is covered
- **WHEN** a reader compares CPU during gameplay
- **THEN** the scenario table includes animated gameplay without subtitles separately from static capture and active dialogue

#### Scenario: Optimization is evidenced
- **WHEN** a change claims lower system load
- **THEN** the change record includes the same-scenario before and after measurements, including the capture child

#### Scenario: Baseline is reproducible
- **WHEN** another machine records the same scenarios with the documented commands
- **THEN** its numbers are reported separately rather than replacing the reference machine's baseline
