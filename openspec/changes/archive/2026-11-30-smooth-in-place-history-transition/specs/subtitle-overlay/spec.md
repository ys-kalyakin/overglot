# Spec Delta

## MODIFIED Requirements

### Requirement: In-place overlay mode

The overlay SHALL provide an in-place display mode selected per profile. In-place mode
SHALL render translated text over the OCR region at recognized block positions and
SHALL NOT render panel history, pending placeholders, or minimum-visible slots. It MAY
render the immediately previous single-card phrase above the current card for the
configured linger time, using the transition in **In-place previous-phrase transition**.
It SHALL remain a non-interactive, click-through layer above fullscreen windows and
SHALL be hidden when no blocks are present.

#### Scenario: In-place mode selected

- **WHEN** the active profile uses in-place mode and current blocks exist
- **THEN** the overlay shows one translated block per recognized block at its source
  position
- **AND** no panel history, pending placeholders, or minimum-visible slots are drawn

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

The in-place overlay SHALL draw a fully opaque background for each current translated
block, covering the original text, and SHALL draw the translation using the configured
overlay font and text color. The previous phrase is the exception: its background and
text SHALL use the configured previous-line dimming. It SHALL fit text inside the block
by wrapping or shrinking, keep each block inside the output, and leave the area outside
blocks transparent.

#### Scenario: Opaque block

- **WHEN** a current translated block is drawn
- **THEN** its background is fully opaque and the original source text is not visible
  through it

#### Scenario: Previous phrase dimmed

- **WHEN** the previous phrase is drawn above the current card
- **THEN** its background and text use the configured previous-line dimming instead of
  full opacity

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

## ADDED Requirements

### Requirement: In-place previous-phrase transition

When a new single-card phrase replaces the displayed phrase, the overlay SHALL animate
the previous phrase from its last on-screen rectangle to the history rectangle above
the current card. The move SHALL take approximately 240 ms with an ease-out curve, SHALL
fade from full opacity to the configured previous-line dimming, and SHALL draw the
previous phrase above the current card while it moves. The current card SHALL NOT be
replaced or resized by the animation.

#### Scenario: Previous phrase slides up

- **WHEN** a new single-card translation replaces the displayed phrase
- **THEN** the previous card moves continuously from its last rectangle to the history
  slot above the new card
- **AND** the move takes approximately 240 ms and ends at the configured dimming

#### Scenario: New line is revealed underneath

- **WHEN** the previous card overlaps the new card at the start of the transition
- **THEN** the new card is drawn beneath the moving previous card
- **AND** it becomes progressively visible as the previous card moves away

#### Scenario: Transition completes

- **WHEN** the transition duration has elapsed
- **THEN** the previous card rests in the history slot without further animation
- **AND** it remains visible there until the configured linger time expires

#### Scenario: Rapid dialogue

- **WHEN** another line becomes ready while a previous-phrase transition is running
- **THEN** the new line waits until the running transition completes
- **AND** two previous cards never animate at the same time

#### Scenario: No previous phrase

- **WHEN** there is no different predecessor or the previous-phrase linger time is zero
- **THEN** the current card appears without a transition

#### Scenario: Dropped animation frames

- **WHEN** the application renders fewer frames than the transition duration expects
- **THEN** the transition still finishes based on elapsed time and never leaves the
  previous card between positions
