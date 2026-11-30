# Spec Delta

## ADDED Requirements

### Requirement: Recognized block geometry

The OCR result SHALL expose every retained detection as a block with normalized text,
confidence, and a frame-local bounding rectangle, grouping only horizontally adjacent
detections on one physical line. The block list SHALL be in reading order and SHALL
represent the same retained detections as the assembled text. Coordinates SHALL use
captured-frame pixels and the frame origin; no block SHALL be created for text rejected
by filtering or duplicate suppression.

#### Scenario: Multiple physical lines

- **WHEN** a frame contains two retained physical text lines
- **THEN** the result contains the assembled text and two blocks in reading order
- **AND** each block has a finite rectangle inside the frame

#### Scenario: Rejected text has no block

- **WHEN** a detection is rejected by confidence, minimum length, plausibility, custom
  filtering, or duplicate suppression
- **THEN** no block is exposed for that detection

#### Scenario: Adjacent fragments form one block

- **WHEN** OCR splits one label into horizontally adjacent boxes on the same line
- **THEN** those boxes form one block with a combined rectangle

#### Scenario: Separate labels stay separate

- **WHEN** two independent labels share a vertical position but have a visible
  horizontal gap
- **THEN** they are exposed as separate blocks
- **AND** neither block covers the other label

#### Scenario: Retained detections are represented

- **WHEN** several blocks are retained
- **THEN** every retained detection contributes to exactly one block and to the
  assembled text
- **AND** no rejected detection contributes to either

#### Scenario: Coordinates are frame-local

- **WHEN** OCR runs on a region offset from the monitor origin
- **THEN** block coordinates are relative to the captured frame, not the monitor

### Requirement: Block geometry availability

The assembled text SHALL remain available when block geometry is absent. In-place
consumers SHALL require geometry and SHALL NOT synthesize positions for text that has
no retained block.

#### Scenario: Geometry absent

- **WHEN** OCR returns assembled text without block geometry
- **THEN** panel mode can still use the assembled text
- **AND** in-place mode does not invent block positions

#### Scenario: Geometry available without re-detection

- **WHEN** a downstream consumer receives a result with blocks
- **THEN** it can place each block without running OCR again
