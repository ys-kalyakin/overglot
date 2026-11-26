# Spec Delta

## MODIFIED Requirements

### Requirement: Non-overlapping placement
The overlay SHALL be placed outside the OCR region. The side SHALL be chosen from the panel's maximum dimensions so it cannot switch while the history grows. While the height changes, the region-facing edge SHALL stay fixed: top for `below`, bottom for `above`. Placement SHALL be validated and SHALL NOT cover the OCR region; when the maximum panel fits on neither side, the system SHALL report a configuration error.

#### Scenario: Preferred placement fits
- **WHEN** the configured overlay position does not intersect the OCR region
- **THEN** the overlay is shown at that position

#### Scenario: Preferred placement intersects
- **WHEN** the configured overlay position would cover part of the OCR region
- **THEN** the system moves it to the nearest non-overlapping position and preserves the setting's intent

#### Scenario: Panel growth below the region
- **WHEN** the panel is placed below the OCR region and gains another populated slot
- **THEN** the top edge stays at the configured gap below the region and the panel grows downward

#### Scenario: Panel growth above the region
- **WHEN** the panel is placed above the OCR region and gains another populated slot
- **THEN** the bottom edge stays at the configured gap above the region and the panel grows upward

#### Scenario: Content changes do not move the panel
- **WHEN** the panel content changes without changing the number of populated slots
- **THEN** the panel keeps the same height, horizontal position, and region-facing edge

#### Scenario: No valid placement
- **WHEN** the maximum panel has no non-overlapping position on the output
- **THEN** the system reports a placement error and hides the overlay instead of covering the region

#### Scenario: No capture feedback
- **WHEN** the overlay is visible and frames are captured for OCR
- **THEN** the captured region contains only game content and never the translation text

### Requirement: Persistent appearance settings
The system SHALL persist the overlay anchor, offset, fixed panel width, maximum history slot count, per-slot line capacity, font size, text color, background opacity, previous-line dimming, placeholder mode, and padding. Changes SHALL apply without restarting the application and SHALL place the overlay on the same output as the capture. The panel height SHALL be derived from the populated history slots and their rendered lines within the configured maximum.

#### Scenario: Live style change
- **WHEN** the user changes the overlay font size or background opacity
- **THEN** the visible overlay updates immediately and the setting survives a restart

#### Scenario: Live history change
- **WHEN** the user changes the maximum number of history slots or the previous-line dimming
- **THEN** the visible panel updates immediately, keeps its region-facing edge, and never exceeds the new maximum height

#### Scenario: Second monitor
- **WHEN** capture is configured on a non-primary monitor
- **THEN** the overlay appears on that monitor next to the captured region

### Requirement: Dialogue history
The overlay SHALL keep the newest line in the current slot and older lines in previous slots above it, dimming previous lines by a configurable amount. Empty history slots SHALL NOT be rendered as blank space: the panel height SHALL follow the populated slots and their rendered text lines up to `history_slots + 1`, and the current slot SHALL stay at the bottom of the panel. When the configured capacity is exceeded, the oldest line SHALL leave from the top.

#### Scenario: Previous line above
- **WHEN** a translation is displayed while an older translation exists
- **THEN** the older translation appears in the slot above the current translation with the configured dimming

#### Scenario: New current line
- **WHEN** a new translation becomes current
- **THEN** it occupies the current slot, the former current line moves to the previous slot, and the panel gains a slot if it was not already at its maximum height

#### Scenario: Single-line history
- **WHEN** only one dialogue line is visible
- **THEN** the panel shows one populated slot and no empty previous slots

#### Scenario: Oldest leaves from the top
- **WHEN** the number of displayed lines exceeds the configured history capacity
- **THEN** the oldest line leaves from the top, all remaining lines keep their relative order, and the panel height stays at its maximum

#### Scenario: Empty history slots
- **WHEN** fewer lines exist than the configured history capacity
- **THEN** only the occupied slots are rendered and the current line stays at the bottom of the panel

#### Scenario: Pending line in history
- **WHEN** a pending line moves from the current slot to a previous slot because a newer line was recognized
- **THEN** its translation still fills that previous slot when it arrives

## REMOVED Requirements

### Requirement: Fixed dialogue panel
**Reason**: The fixed-maximum-height panel left empty history slots visible and did not match the requested behavior of a panel that grows with the dialogue history.

**Migration**: Replace assumptions about a constant panel height with the height derived from the populated slots. Configuration keys and overlay style fields remain unchanged; only the runtime surface height varies within the existing maximum.

## ADDED Requirements

### Requirement: Dynamic panel height
The dialogue panel SHALL derive its height from the populated dialogue slots and their rendered text lines, from one slot up to the configured maximum of `history_slots + 1`. Empty history slots, unused per-slot line capacity, and a trailing slot gap SHALL NOT be rendered. The panel width SHALL remain derived from `max_width_px` and the output width.

#### Scenario: One dialogue line
- **WHEN** the panel contains one one-line translation
- **THEN** its height covers exactly one rendered line plus padding

#### Scenario: No unused space below the text
- **WHEN** a translation occupies fewer lines than `slot_lines`
- **THEN** the panel does not reserve the unused line capacity below it

#### Scenario: Surface resize
- **WHEN** the populated slot count changes while the overlay is visible
- **THEN** the surface is resized and the panel keeps the same output, horizontal center, and region-facing edge

#### Scenario: Growing history
- **WHEN** a second dialogue line enters the history
- **THEN** the panel height grows to cover two populated slots and the existing lines keep their order

#### Scenario: Maximum history
- **WHEN** the number of dialogue lines reaches `history_slots + 1`
- **THEN** the panel reaches its maximum height and later lines replace the oldest line without growing further

#### Scenario: Long wrapped line
- **WHEN** a translation wraps to multiple text lines within one slot
- **THEN** the panel height grows by the wrapped lines, no dialogue slot is added, and the text stays within the configured per-slot line limit

#### Scenario: Width is stable
- **WHEN** the panel height changes
- **THEN** its width and horizontal position remain unchanged

#### Scenario: Panel hidden
- **WHEN** no dialogue line remains visible
- **THEN** the panel is hidden instead of showing an empty one-slot box

### Requirement: Adjacent duplicate translation suppression
The overlay SHALL NOT display two adjacent populated slots with identical normalized rendered text. When adjacent ready rows normalize to the same text, only the newest row SHALL be shown and the panel height SHALL reflect the remaining rows. Pending placeholders that are intentionally identical, such as dots, SHALL keep their reserved slots and SHALL NOT be collapsed by this rule.

#### Scenario: Identical adjacent translations
- **WHEN** two adjacent history rows would render the same translated text after normalization
- **THEN** only the newest row is displayed and the older row is omitted

#### Scenario: Different adjacent translations
- **WHEN** two adjacent history rows render different translated text
- **THEN** both rows are displayed in recognition order

#### Scenario: Pending placeholders
- **WHEN** two adjacent pending rows both show the dots placeholder
- **THEN** both slots remain reserved and visible until their translations arrive
