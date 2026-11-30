# Spec Delta

## ADDED Requirements

### Requirement: In-place block translation

In in-place mode the pipeline SHALL treat each recognized block as an independent
translation unit and SHALL keep its source geometry attached to the translation. It
SHALL reuse a translation for an unchanged block across frames, discard results for
removed blocks, and bound concurrent requests by the configured in-flight limit.

#### Scenario: Multiple blocks

- **WHEN** OCR returns two retained blocks
- **THEN** the pipeline requests and tracks two translations
- **AND** each translation remains associated with its source rectangle

#### Scenario: Unchanged block

- **WHEN** the same block text and rectangle reappear in a later frame
- **THEN** its existing translation is reused
- **AND** no new translation request is made for it

#### Scenario: Block disappears

- **WHEN** a block disappears before its translation completes
- **THEN** its request is cancelled or its late result is discarded
- **AND** no card is shown for it

#### Scenario: Concurrency is bounded

- **WHEN** the current frame contains more blocks than the configured in-flight limit
- **THEN** the number of active translation requests does not exceed that limit

### Requirement: In-place block reconciliation

Across consecutive frames the pipeline SHALL match blocks by normalized text and
overlapping geometry. An unchanged block SHALL keep its translation; a moved block
SHALL keep its translation and update its geometry; changed text SHALL create a new
translation. Duplicate or overlapping blocks SHALL be represented once.

#### Scenario: Block moves

- **WHEN** a retained block keeps its text but its rectangle moves
- **THEN** its translation is retained
- **AND** the attached rectangle is updated

#### Scenario: Text changes

- **WHEN** a block's normalized text changes
- **THEN** a new translation is requested
- **AND** the previous translation is not shown for the new text

#### Scenario: Duplicate blocks

- **WHEN** two recognized blocks have the same normalized text in one result
- **THEN** they are represented by one in-place entry
- **AND** one card is drawn

#### Scenario: Reading order changes

- **WHEN** retained blocks are reordered between frames
- **THEN** their display order follows the current reading order
- **AND** their translations are preserved

### Requirement: In-place mode bypasses panel lifecycle

In in-place mode the pipeline SHALL NOT reserve display slots, enforce minimum visible
time, keep previous or pending panel entries, or record translation history. It SHALL
emit only current-frame in-place content and SHALL hide the in-place overlay when the
current result has no blocks.

#### Scenario: No history record

- **WHEN** an in-place translation is displayed
- **THEN** no translation-history record is created
- **AND** the history reader does not gain an entry for it

#### Scenario: No minimum visible time

- **WHEN** a block is replaced by a new block
- **THEN** the new translation is shown without waiting for the panel minimum visible
  time

#### Scenario: No current blocks

- **WHEN** OCR produces no text or all blocks are filtered out
- **THEN** the in-place overlay is hidden
- **AND** the pipeline continues watching for the next result

#### Scenario: Panel mode unchanged

- **WHEN** the profile uses panel mode
- **THEN** display slots, pacing, placeholders, and history continue to behave as before
