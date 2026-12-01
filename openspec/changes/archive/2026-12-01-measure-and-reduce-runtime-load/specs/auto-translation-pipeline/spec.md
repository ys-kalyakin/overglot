# Spec Delta

## MODIFIED Requirements

### Requirement: Recovery and diagnostics
The pipeline SHALL survive OCR, translation, or overlay errors without exiting, SHALL report the failing stage, and SHALL continue processing later frames. It SHALL expose diagnostics including frame timing, OCR duration, translation duration, time to first streamed token, stream completion duration, partial update count, stream failure count, skip reasons, recognized, translated, and displayed line counts, pending display queue depth, and display drops. It SHALL additionally expose idle-lock enter and exit events, the accumulated time spent in the idle lock, sampling interval transitions, and fast-detection bursts. It SHALL accumulate total time and run counts for OCR, translation, and overlay rendering, and count forwarded frames and frames skipped as unchanged, OCR-busy, or idle-locked, so per-stage averages and frame attribution are available in a release build.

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

#### Scenario: Cumulative stage totals
- **WHEN** OCR, translation, or overlay work completes several times
- **THEN** diagnostics report the accumulated time and count for that stage

#### Scenario: Frame skip attribution
- **WHEN** frames are forwarded, skipped as unchanged, skipped while OCR is busy, or skipped while idle-locked
- **THEN** diagnostics report each count separately
