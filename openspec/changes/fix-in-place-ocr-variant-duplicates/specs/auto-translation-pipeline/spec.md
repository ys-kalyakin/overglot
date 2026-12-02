# Spec Delta

## MODIFIED Requirements

### Requirement: In-place block reconciliation

Across consecutive frames the pipeline SHALL match blocks by normalized text and overlapping geometry, treating minor OCR re-read variation as the same block. A matched re-read SHALL keep its card identity and translation and update its geometry; genuinely changed text SHALL create a new translation. Duplicate or overlapping blocks SHALL be represented once.

#### Scenario: Block moves

- **WHEN** a retained block keeps its text but its rectangle moves
- **THEN** its translation is retained
- **AND** the attached rectangle is updated

#### Scenario: OCR punctuation variant

- **WHEN** a block reappears with the same text except for whitespace or punctuation
- **THEN** its existing card, identity, and translation are retained
- **AND** no second translation is requested
- **AND** the old translation is not shown as a previous phrase

#### Scenario: OCR character variant

- **WHEN** a longer block reappears with a small character-level OCR misread and an overlapping rectangle
- **THEN** its existing card, identity, and translation are retained
- **AND** no second translation is requested

#### Scenario: Variant while translation is pending

- **WHEN** an OCR variant arrives before the first translation completes
- **THEN** the pending request remains the only request for that block
- **AND** the result is shown once

#### Scenario: Text changes

- **WHEN** a block's normalized text changes beyond OCR re-read variation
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
