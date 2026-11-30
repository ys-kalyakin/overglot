# Spec Delta

## ADDED Requirements

### Requirement: In-place overlay mode

The overlay SHALL provide an in-place display mode selected per profile. In-place mode
SHALL render translated text over the OCR region at recognized block positions and
SHALL NOT render panel history, previous entries, pending placeholders, or
minimum-visible slots. It SHALL remain a non-interactive, click-through layer above
fullscreen windows and SHALL be hidden when no blocks are present.

#### Scenario: In-place mode selected

- **WHEN** the active profile uses in-place mode and current blocks exist
- **THEN** the overlay shows one translated block per recognized block at its source
  position
- **AND** no panel history, previous entries, or placeholders are drawn

#### Scenario: No current blocks

- **WHEN** the current result has no blocks
- **THEN** the in-place overlay is hidden

#### Scenario: Input passes through

- **WHEN** the in-place overlay is visible
- **THEN** pointer, touch, and keyboard input continue to reach the game
- **AND** the overlay takes no keyboard focus

#### Scenario: Panel mode remains the default

- **WHEN** the profile uses panel mode or has no stored mode
- **THEN** the existing panel overlay behavior is unchanged

### Requirement: In-place block rendering

The in-place overlay SHALL draw a fully opaque background for each translated block,
covering the original text, and SHALL draw the translation using the configured
overlay font and text color. It SHALL fit text inside the block by wrapping or
shrinking, keep each block inside the output, and leave the area outside blocks
transparent.

#### Scenario: Opaque block

- **WHEN** a translated block is drawn
- **THEN** its background is fully opaque and the original source text is not visible
  through it

#### Scenario: Long translation

- **WHEN** the translation does not fit at the configured text size
- **THEN** it is wrapped or shrunk until it fits inside the block
- **AND** no text is drawn outside the block

#### Scenario: Transparent outside blocks

- **WHEN** the in-place overlay contains gaps between blocks
- **THEN** the game remains visible through those gaps

#### Scenario: Block near an output edge

- **WHEN** a block rectangle would extend past the output boundary
- **THEN** the block is clamped inside the output

### Requirement: In-place translation readiness

The in-place overlay SHALL draw a block only when its translation is available. It SHALL
NOT draw source text, placeholders, or empty opaque rectangles while a translation is
pending or failed; the original game text remains visible until the translated block is
ready.

#### Scenario: Translation pending

- **WHEN** a recognized block has no translation yet
- **THEN** no card is drawn for it and the original game text remains visible

#### Scenario: Translation failed

- **WHEN** a block translation fails
- **THEN** no card is drawn for it and the original game text remains visible
- **AND** the failure is reported in diagnostics

#### Scenario: Translation ready

- **WHEN** a block translation arrives
- **THEN** the translated card appears at that block's source rectangle

### Requirement: In-place capture safety

The in-place overlay SHALL be excluded from the monitor capture used for OCR while it
covers the OCR region. If exclusion is unavailable or fails, the system SHALL NOT draw
in-place blocks over that region, SHALL report an actionable error, and SHALL keep
capture, OCR, and translation running. If exclusion is lost, the overlay SHALL be
hidden before the next OCR sample.

#### Scenario: Exclusion active

- **WHEN** in-place blocks cover the OCR region
- **THEN** the overlay surface is excluded from the capture used for OCR
- **AND** OCR sees the game beneath it, not the translated cards

#### Scenario: Exclusion unavailable

- **WHEN** capture exclusion cannot be established
- **THEN** no in-place blocks are drawn over the OCR region
- **AND** an actionable error is reported
- **AND** the capture and OCR loops continue

#### Scenario: Exclusion lost

- **WHEN** capture exclusion is lost while in-place blocks are visible
- **THEN** the overlay is hidden before the next OCR sample

#### Scenario: No OCR feedback

- **WHEN** OCR runs while the in-place overlay is visible
- **THEN** translated card text is not recognized as source dialogue

### Requirement: In-place lifecycle

The in-place overlay SHALL show only blocks from the current recognized frame. When a
block disappears, its card SHALL be removed; when a block moves, its card SHALL follow;
when its text changes, the old card SHALL be replaced. The overlay SHALL hide on pause,
capture loss, profile switch, and exit.

#### Scenario: Block disappears

- **WHEN** a block present in the previous frame is absent from the current frame
- **THEN** its card is removed

#### Scenario: Block moves

- **WHEN** a retained block's rectangle changes between frames
- **THEN** its card is drawn at the new rectangle

#### Scenario: Pause or capture loss

- **WHEN** the pipeline pauses or capture is lost
- **THEN** the in-place overlay is hidden
- **AND** current blocks may be shown again after resume and a fresh OCR result

#### Scenario: Profile switch

- **WHEN** the active profile changes
- **THEN** cards from the previous profile are cleared before new content is shown
