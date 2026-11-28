# Spec Delta

## MODIFIED Requirements

### Requirement: Recovery and diagnostics
The pipeline SHALL survive OCR, translation, or overlay errors without exiting, SHALL report the failing stage, and SHALL continue processing later frames. It SHALL expose diagnostics including frame timing, OCR duration, translation duration, time to first streamed token, stream completion duration, partial update count, stream failure count, skip reasons, recognized, translated, and displayed line counts, pending display queue depth, and display drops. It SHALL additionally expose idle-lock enter and exit events, the accumulated time spent in the idle lock, sampling interval transitions, and fast-detection bursts.

#### Scenario: OCR failure
- **WHEN** a recognition run fails
- **THEN** the error is reported and later frames are still processed

#### Scenario: Translation failure
- **WHEN** a translation request fails
- **THEN** the failure is shown in that line's slot, later lines are still translated and displayed, and the application remains responsive

#### Scenario: Diagnostics
- **WHEN** diagnostics are enabled
- **THEN** each pipeline step records why a frame was skipped or processed, how long each stage took, and how many lines are pending or were dropped

#### Scenario: Streaming diagnostics
- **WHEN** a streamed translation runs
- **THEN** diagnostics record its time to first token, completion duration, partial updates, and any stream failure

#### Scenario: Display backlog
- **WHEN** OCR recognizes lines faster than translations complete
- **THEN** the diagnostics show a growing pending display queue without silently dropping recognized lines

#### Scenario: Idle lock diagnostics
- **WHEN** the pipeline enters or exits the idle lock
- **THEN** diagnostics record the transition and the accumulated time spent in the lock

#### Scenario: Cadence diagnostics
- **WHEN** the sampling interval changes ladder level or a fast-detection burst runs
- **THEN** diagnostics record the interval transition or the burst

## ADDED Requirements

### Requirement: Content-stability idle lock entry
When the static-content idle mode is enabled and recognized text stays similar across the configured consecutive OCR passes, the pipeline SHALL enter an idle lock: OCR and translation stop while the overlay keeps the last state.

#### Scenario: Enter idle on stable text
- **WHEN** idle mode is enabled and recognized text stays similar across the configured consecutive OCR passes
- **THEN** OCR and translation work stop and the overlay keeps showing the last state instead of hiding it

#### Scenario: Animated frames still enter idle
- **WHEN** animation or compression noise keeps frames changing enough to rerun OCR while recognized text stays similar across the configured consecutive passes
- **THEN** the idle lock is entered even though changed-frame gating alone never skipped those frames

#### Scenario: Idle mode disabled
- **WHEN** the active profile has the static-content idle mode off
- **THEN** the pipeline keeps sampling and running OCR at the fixed cadence with no idle lock

### Requirement: Idle lock release
The idle lock SHALL release only when region change exceeds the unlock threshold, strictly higher than the enter threshold, after the lock has been held for the minimum idle time. While region change stays between the two thresholds the pipeline SHALL keep its current state without cycling. Manual pause SHALL remain available and override the lock.

#### Scenario: Unlock on real change
- **WHEN** the idle lock is held and the region change exceeds the unlock threshold after the minimum idle time
- **THEN** OCR and translation resume and a new subtitle is recognized and translated as usual

#### Scenario: Minimum idle time holds the lock
- **WHEN** the region change exceeds the unlock threshold while the lock has been held for less than the minimum idle time
- **THEN** the lock is not released until both the unlock threshold and the minimum idle time are satisfied

#### Scenario: Hysteresis between thresholds
- **WHEN** the region change stays between the enter and unlock thresholds
- **THEN** the pipeline keeps its current idle or active state without rapid cycling

#### Scenario: Manual pause overrides idle
- **WHEN** the user pauses while the idle lock is held
- **THEN** the pause behavior applies with the overlay hidden, and on resume the idle lock is cleared and re-entered only when the entry conditions hold again

#### Scenario: Profile switch exits idle
- **WHEN** the active profile changes while the idle lock is held
- **THEN** the idle lock is cleared with the session reset and the pipeline processes the new profile normally

### Requirement: Adaptive sampling cadence
When the static-content idle mode is enabled and frames show no significant change, the pipeline SHALL stretch the sampling interval through the configured active, idle, and deep-idle ladder while the capture session stays up. When change returns after a still period long enough to reach the deep-idle level, it SHALL sample at the active interval for the configured fast-detection burst before stretching again. With idle mode disabled the interval SHALL stay at the active cadence.

#### Scenario: Stretched sampling during stillness
- **WHEN** idle mode is enabled and frames keep showing no significant change
- **THEN** the sampling interval stretches through the idle and deep-idle ladder levels while capture continues

#### Scenario: Fast-detection burst
- **WHEN** change returns after the region has been still long enough to reach the deep-idle level
- **THEN** the pipeline samples at the active interval for the configured burst before stretching the interval again

#### Scenario: Capture session stays up
- **WHEN** the sampling interval stretches or a burst runs
- **THEN** the capture session continues without a restart and only the sampling cadence changes

#### Scenario: New dialogue is not missed
- **WHEN** a new subtitle appears during or right after a fast-detection burst
- **THEN** the changed frame is sampled and processed at the active cadence instead of waiting for a stretched interval

#### Scenario: Fixed cadence when disabled
- **WHEN** the static-content idle mode is disabled
- **THEN** the sampling interval stays at the active cadence
