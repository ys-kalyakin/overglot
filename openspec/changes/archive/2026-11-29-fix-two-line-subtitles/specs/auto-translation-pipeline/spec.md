# Spec Delta

## MODIFIED Requirements

### Requirement: Whitespace-insensitive OCR line identity

When OCR re-reports the same visible characters with different word spacing or a different number of physical lines, the pipeline SHALL treat the variant as the same dialogue line. It SHALL compare the flattened visible characters, ignoring whitespace and line breaks, and SHALL NOT allocate another visible slot or start another translation request for that variant.

#### Scenario: OCR joins or splits words

- **WHEN** OCR first reports `Collectsixhookers...` and then reports `Collectsix hookers...` or `Collect six hookers...`
- **THEN** the pipeline keeps one dialogue line, one slot, and the existing translation request

#### Scenario: Line-break variant

- **WHEN** OCR reports the same visible characters first as one line and then as two physical lines
- **THEN** the pipeline keeps one dialogue line, refreshes its source in place, and does not allocate a second slot or request

#### Scenario: Spacing variant is not a new history occurrence

- **WHEN** a spacing-only or line-break-only variant arrives after the line is already displayed
- **THEN** the line is refreshed in place and does not appear twice in the panel

## ADDED Requirements

### Requirement: Multi-line subtitle block is one line
The pipeline SHALL treat a recognized multi-line block as one dialogue line. It SHALL apply one settle deadline, one recognition sequence and revision, one translation request and cache key, one reserved display slot, and one history row per block. Line breaks SHALL NOT create additional lines, slots, or translation requests, and the block SHALL retain its line breaks for rendering.

#### Scenario: Two-line block is one request
- **WHEN** OCR returns a two-line subtitle block
- **THEN** the pipeline sends one translation request containing both lines and reserves one display slot

#### Scenario: Two-line block is one history row
- **WHEN** a two-line block is displayed
- **THEN** the panel contains one entry for the block, rendered as up to two text lines within its slot

#### Scenario: Independent lines remain separate
- **WHEN** OCR returns one line in one pass and a different, unrelated line in a later pass
- **THEN** the pipeline may create separate dialogue lines instead of merging them

#### Scenario: Growth of a two-line block
- **WHEN** a recognized two-line block grows or changes within the growth window
- **THEN** the block remains one line with one revised translation request and one slot

### Requirement: Cross-frame fragment coalescing
The pipeline SHALL merge a later recognition that is a prefix, suffix, or adjacent continuation of the current line into that line instead of starting a new subtitle. It SHALL merge only when the fragment is consistent with the current block's visible text and arrives within the growth settle window. A recognition that does not match the current block SHALL remain a new subtitle candidate.

#### Scenario: Top line then bottom line
- **WHEN** OCR first returns the top line of a subtitle and then returns its bottom line within the growth window
- **THEN** the pipeline merges them into one dialogue line in reading order and translates the combined block once

#### Scenario: Bottom line then top line
- **WHEN** the fragment order is reversed across frames
- **THEN** the pipeline still merges them into one dialogue line with top-to-bottom source order

#### Scenario: Independent next subtitle
- **WHEN** the later recognition is an unrelated sentence and not a prefix, suffix, or adjacent continuation
- **THEN** the pipeline starts a new subtitle instead of merging it

#### Scenario: Fragment outside the window
- **WHEN** a matching fragment arrives after the growth settle window has expired
- **THEN** the pipeline does not merge it into the old line and treats it as a new candidate

### Requirement: Multi-line subtitle render contract
The pipeline SHALL pass a block's line breaks to the panel and SHALL render a multi-line line inside one reserved slot, up to `overlay.slot_lines`. Panel height SHALL be derived from rendered text lines, not from the number of source lines, and a block that exceeds the slot limit SHALL be truncated as a whole.

#### Scenario: Two-line block in one slot
- **WHEN** a two-line block with a two-line translation is displayed
- **THEN** the panel shows two text lines in one slot without consuming a second dialogue slot

#### Scenario: Slot limit reached
- **WHEN** a multi-line block needs more lines than `overlay.slot_lines`
- **THEN** the block is truncated with an ellipsis and the panel does not grow beyond the slot limit

#### Scenario: One-line translation of a two-line block
- **WHEN** the translation is a single line but the source had two lines
- **THEN** it still occupies one dialogue slot and wraps only when its rendered width requires it

### Requirement: Multi-line subtitle diagnostics
The pipeline SHALL expose diagnostics for the number of recognized multi-line blocks, the number of cross-frame fragments merged into a block, and the number of fragments that could not be attributed to the current block.

#### Scenario: Multi-line block counted
- **WHEN** OCR returns a block containing more than one physical line
- **THEN** the multi-line-block diagnostic increases

#### Scenario: Merged fragment counted
- **WHEN** a cross-frame fragment is merged into the current block
- **THEN** the merged-fragment diagnostic increases

#### Scenario: Unmatched fragment counted
- **WHEN** a fragment is not merged because it does not match the current block
- **THEN** the unmatched-fragment diagnostic increases and the fragment can become a new subtitle
