# Spec Delta

## ADDED Requirements

### Requirement: In-place line grouping modes

In in-place mode the pipeline SHALL group vertically adjacent recognized blocks into display blocks according to the active profile's `overlay.in_place_grouping` mode before filtering, reconciliation, queueing, and translation. In `nearby` mode it SHALL merge blocks that overlap horizontally and sit within half the taller block height. In `background` mode it SHALL merge only blocks that the frame shows on one continuous background plate. Panel mode SHALL be unaffected.

#### Scenario: Nearby merges one dialogue box

- **WHEN** the profile uses `nearby` and two recognized lines in one dialogue box sit within half a line height
- **THEN** the lines become one display block with a combined rectangle
- **AND** one translation is requested for the combined text

#### Scenario: Nearby merges different plates

- **WHEN** the profile uses `nearby` and a speaker name tab sits directly above the dialogue text
- **THEN** the name and the text become one display block

#### Scenario: Background merges one plate

- **WHEN** the profile uses `background` and two recognized lines sit inside one dialogue box with the same background between them
- **THEN** the lines become one display block and one translation

#### Scenario: Background keeps choice bubbles separate

- **WHEN** the profile uses `background` and two answer bubbles have a different background between them
- **THEN** each bubble remains a separate display block
- **AND** each bubble gets its own translation and card

#### Scenario: Background keeps the name separate

- **WHEN** the profile uses `background` and a speaker name is drawn on a tab whose background differs from the dialogue box below it
- **THEN** the name remains a separate display block

#### Scenario: Grouped block is one translation unit

- **WHEN** several recognized blocks are grouped into one display block
- **THEN** the pipeline applies filters and plausibility rules to the combined text once
- **AND** it requests one translation and draws one card for that block

#### Scenario: Panel mode unaffected

- **WHEN** the profile uses panel mode
- **THEN** recognized blocks and dialogue lines behave as before

### Requirement: In-place background plate detection

In `background` mode the pipeline SHALL compare the pixels of the captured frame inside the upper block, inside the lower block, and in the gap band between them. It SHALL merge the blocks only when the gap band is uniform and its color is close to both block interiors; a different or non-uniform gap SHALL keep them separate. When the captured frame is unavailable, the pipeline SHALL use `nearby` behavior. It SHALL count pairs that background grouping kept separate in the pipeline diagnostics.

#### Scenario: Uniform gap matches both interiors

- **WHEN** the gap band between two stacked blocks has one uniform color close to the background inside both blocks
- **THEN** the blocks are merged into one display block

#### Scenario: Gap differs from the blocks

- **WHEN** the two blocks have light interiors and the gap band is dark
- **THEN** the blocks remain separate

#### Scenario: Gap is not uniform

- **WHEN** the gap band contains several colors, a visible edge, or a strong gradient
- **THEN** the blocks remain separate

#### Scenario: Frame unavailable

- **WHEN** background grouping runs without a captured frame for the OCR result
- **THEN** it groups the blocks with the `nearby` rule

#### Scenario: Separation is diagnosable

- **WHEN** background grouping keeps a candidate pair separate
- **THEN** the pipeline diagnostics count that separation

## MODIFIED Requirements

### Requirement: In-place block translation

In in-place mode the pipeline SHALL treat each display block — a recognized block after
line grouping — as an independent translation unit and SHALL keep its source geometry
attached to the translation. It SHALL reuse a translation for an unchanged block across
frames, discard results for removed blocks, and bound concurrent requests by the
configured in-flight limit.

#### Scenario: Multiple blocks

- **WHEN** OCR returns two retained blocks that the active grouping keeps separate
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
