# Spec Delta

## MODIFIED Requirements

### Requirement: Multi-line subtitle block is one line
The pipeline SHALL treat a recognized multi-line block as one dialogue line. It SHALL apply one settle deadline, one recognition sequence and revision, one translation request and cache key, one reserved display slot, and one history row per block. Line breaks SHALL NOT create additional lines, slots, or translation requests, and the block SHALL retain its line breaks for rendering.

#### Scenario: Two-line block is one request
- **WHEN** OCR returns a two-line subtitle block
- **THEN** the pipeline sends one translation request containing both lines and reserves one display slot

#### Scenario: Two-line block is one history row
- **WHEN** a two-line block is displayed
- **THEN** the panel contains one entry for the block; its intentional breaks are preserved, and wrapping may add more rendered lines

#### Scenario: Independent lines remain separate
- **WHEN** OCR returns one line in one pass and a different, unrelated line in a later pass
- **THEN** the pipeline may create separate dialogue lines instead of merging them

#### Scenario: Growth of a two-line block
- **WHEN** a recognized two-line block grows or changes within the growth window
- **THEN** the block remains one line with one revised translation request and one slot

### Requirement: Multi-line subtitle render contract
The pipeline SHALL pass a block's line breaks to the panel and SHALL render a multi-line block inside one reserved slot. A previous entry SHALL be limited to `overlay.slot_lines`; the newest entry SHALL wrap to its full text and may grow the panel within the output-space budget. Panel height SHALL be derived from rendered text lines, not source line count. Only a block that exceeds the physical output-space budget SHALL be truncated as a whole.

#### Scenario: Two-line block in one slot
- **WHEN** a two-line block with a two-line translation is displayed
- **THEN** the panel shows two text lines in one slot without consuming a second dialogue slot

#### Scenario: Slot limit reached
- **WHEN** the newest multi-line block needs more lines than `overlay.slot_lines`
- **THEN** it renders all wrapped lines and the panel grows, without using a second slot

#### Scenario: Previous block exceeds the line limit
- **WHEN** a previous multi-line block needs more lines than `overlay.slot_lines`
- **THEN** it is truncated with an ellipsis and the panel does not grow for it

#### Scenario: Output limit reached
- **WHEN** the newest block cannot fit in the output space available to the panel
- **THEN** it is truncated with an ellipsis and the panel stays inside the output

#### Scenario: One-line translation of a two-line block
- **WHEN** the translation is a single line but the source had two lines
- **THEN** it still occupies one dialogue slot and wraps only when its rendered width requires it
