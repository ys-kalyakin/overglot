# Spec Delta

## MODIFIED Requirements

### Requirement: Minimum recognized text length

The pipeline SHALL ignore recognized source text shorter than the configured minimum character count. The default SHALL be 15 characters and a value of 0 SHALL disable the filter. Ignored text SHALL NOT create or modify a dialogue line and SHALL NOT be translated or displayed. The pipeline SHALL treat an ignored short recognition as absent source for history-linger purposes. In in-place mode this minimum-length check SHALL NOT apply, because that mode translates short menu and HUD labels.

#### Scenario: Short OCR garbage

- **WHEN** OCR reports a fragment shorter than the configured minimum
- **THEN** no line is created, no translation request is made, and no overlay slot is reserved

#### Scenario: Typewriter reaches the threshold

- **WHEN** a growing subtitle is shorter than the minimum and later reaches the configured length
- **THEN** a line is created only from the version that meets the threshold

#### Scenario: Existing line is protected

- **WHEN** a valid line is visible and OCR briefly reports only a shorter fragment of it
- **THEN** the visible line keeps its previous source text and the short fragment does not replace it

#### Scenario: Short text is treated as absence

- **WHEN** the source disappears and OCR reports only short noise
- **THEN** history linger starts as if no text were recognized

#### Scenario: Filter disabled

- **WHEN** the minimum is configured as 0
- **THEN** every non-empty recognized text can start or update a line as before

#### Scenario: Short in-place label

- **WHEN** in-place mode recognizes a short menu or HUD label that passes the active filters and plausibility rules but is shorter than the configured minimum
- **THEN** the label is translated and rendered in place

## ADDED Requirements

### Requirement: In-place recognized-block gating

In in-place mode the pipeline SHALL apply the active profile filters and dialogue-plausibility rules to each recognized block's text before reconciliation, queueing, cache reuse, or translation. A block that fails either check SHALL NOT create or update a card, request a translation, or reuse a cached translation. When every block fails, the overlay SHALL hide through the in-place no-text path.

#### Scenario: Filtered plate block

- **WHEN** in-place OCR returns only a vehicle plate and a profile filter matches it
- **THEN** no translation is requested, no card is created, and the filter skip reason is recorded

#### Scenario: Unfiltered plate-like block

- **WHEN** in-place OCR returns a plate-like string such as `LC5241` and no profile filter matches it
- **THEN** the plausibility rules reject it, so no translation is requested and no card is created

#### Scenario: HUD counter block

- **WHEN** in-place OCR returns a counter-like string such as `01:03`
- **THEN** the plausibility rules reject it, so no translation is requested and no card is created

#### Scenario: Dialogue block still passes

- **WHEN** in-place OCR returns a plausible dialogue block
- **THEN** the block is queued and translated as before

#### Scenario: Filter leaves plausible text

- **WHEN** in-place OCR returns `GET IN THE CAR LC 5241` and a profile filter matches only the plate
- **THEN** the plate is removed and the remaining text is translated and rendered in place

#### Scenario: Every block fails

- **WHEN** every recognized in-place block fails a filter or the plausibility rules
- **THEN** no translation is requested
- **AND** the overlay follows the in-place no-text behavior
- **AND** capture keeps watching for the next result

### Requirement: In-place rejected-block cleanup

When a block that is displayed or awaiting translation stops passing the in-place text checks, the pipeline SHALL cancel its pending request and remove it from current-frame content. A late translation for that block SHALL NOT be shown.

#### Scenario: Displayed block becomes filtered

- **WHEN** a card is visible for a block and the next recognition at that position is emptied by a profile filter
- **THEN** the old card is no longer part of current-frame content
- **AND** any pending request for it is cancelled

#### Scenario: Pending block becomes implausible

- **WHEN** a translation is pending for a block and the next recognition at that position becomes implausible
- **THEN** the pending request is cancelled
- **AND** its late result is not rendered as a card
