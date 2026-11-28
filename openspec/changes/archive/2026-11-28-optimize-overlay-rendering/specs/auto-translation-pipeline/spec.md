# Spec Delta

## ADDED Requirements

### Requirement: Overlay rendering does not stall the pipeline

The pipeline SHALL continue capture, OCR, translation, queuing, and status processing while the overlay renders. An accepted overlay update SHALL NOT block the pipeline loop, and a slow or failed render SHALL NOT delay later frames, translations, or overlay updates. Overlay render failures SHALL be reported through the existing pipeline error path.

#### Scenario: Slow overlay render
- **WHEN** an overlay render takes longer than a pipeline tick
- **THEN** capture, OCR, translation, and queue processing continue, and subsequent panels are still delivered

#### Scenario: Overlay render failure
- **WHEN** an overlay render fails
- **THEN** the failure is reported as a pipeline error and later frames and translations are still processed

#### Scenario: New panel during an older render
- **WHEN** the pipeline produces a new panel while an older panel is still rendering
- **THEN** the pipeline submits the new panel without waiting and the newer content can supersede the older render

### Requirement: Overlay update diagnostics

The pipeline diagnostics SHALL include the duration of the most recent overlay render and the number of overlay updates that were coalesced or discarded because a newer panel superseded them.

#### Scenario: Diagnostics after coalescing
- **WHEN** overlay updates are superseded before rendering
- **THEN** the pipeline diagnostics report the number of superseded updates

#### Scenario: Diagnostics after a slow render
- **WHEN** an overlay render completes
- **THEN** the pipeline diagnostics report its duration
