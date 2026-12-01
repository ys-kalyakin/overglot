# Spec Delta

## MODIFIED Requirements

### Requirement: In-place block rendering

The in-place overlay SHALL draw a fully opaque background for each current block,
covering the original text, and SHALL draw the translation using the configured
overlay font and text color. The previous phrase is the exception: its background
and text SHALL use previous-line dimming. A current card SHALL grow within the
captured OCR region to fit its full translation before the text is ellipsized.
Each block SHALL stay inside the output, and the area outside blocks SHALL remain
transparent.

#### Scenario: Opaque block

- **WHEN** a current translated block is drawn
- **THEN** its background is fully opaque and the original source text is not visible
  through it

#### Scenario: Previous phrase dimmed

- **WHEN** the previous phrase is drawn above the current card
- **THEN** its background and text use the configured previous-line dimming instead of
  full opacity

#### Scenario: Long translation

- **WHEN** the translation does not fit the source rectangle at the configured text size
- **THEN** it is wrapped and the card grows within the OCR region until the full text
  fits
- **AND** no text is drawn outside the card

#### Scenario: Card grows in both directions

- **WHEN** a translation is too long for the source rectangle's height at the legibility
  floor
- **THEN** the card first widens around the source rectangle's center, then becomes
  taller, keeping its top edge when the bottom stays inside the region and shifting up
  when it would not
- **AND** the full translation is visible inside the card

#### Scenario: Card reaches a region edge

- **WHEN** a grown card would extend past the OCR region surface
- **THEN** the card is clamped or shifted so it remains fully inside the region
- **AND** no part of the card is drawn outside the overlay surface

#### Scenario: Region cannot contain the translation

- **WHEN** the full translation cannot fit anywhere in the OCR region even at the
  legibility floor and maximum card width
- **THEN** the card stays fully inside the region and the text is ellipsized

#### Scenario: Previous phrase keeps its transition rectangle

- **WHEN** a grown current card replaces the previous phrase and the previous phrase
  starts its upward transition
- **THEN** the previous phrase is fitted inside its transition rectangle and does not
  expand over the current card

#### Scenario: Transparent outside blocks

- **WHEN** the in-place overlay contains gaps between blocks
- **THEN** the game remains visible through those gaps

#### Scenario: Block near an output edge

- **WHEN** a block rectangle would extend past the output boundary
- **THEN** the block is clamped inside the output
