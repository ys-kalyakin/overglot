# Spec Delta

## MODIFIED Requirements

### Requirement: Non-overlapping placement
The `below` and `above` modes SHALL place the panel outside the OCR region. The side SHALL be chosen from the maximum dimensions so it cannot switch while history grows. The region-facing edge SHALL stay fixed as height changes: top for `below`, bottom for `above`. The current entry MAY make the live panel taller than the maximum footprint; the side choice SHALL stay based on that footprint. If the maximum panel fits on neither side, the system SHALL report a configuration error.

#### Scenario: Preferred placement fits
- **WHEN** the configured overlay position does not intersect the OCR region
- **THEN** the overlay is shown at that position

#### Scenario: Preferred placement intersects
- **WHEN** the configured overlay position would cover part of the OCR region
- **THEN** the system moves it to the nearest non-overlapping position and preserves the setting's intent

#### Scenario: Panel growth below the region
- **WHEN** the panel is placed below the OCR region and its content needs more space
- **THEN** the top edge stays at the configured gap below the region and the panel grows downward

#### Scenario: Panel growth above the region
- **WHEN** the panel is placed above the OCR region and its content needs more space
- **THEN** the bottom edge stays at the configured gap above the region and the panel grows upward

#### Scenario: Content changes do not move the panel
- **WHEN** panel content changes without changing the number of populated slots
- **THEN** the panel keeps the same horizontal position and region-facing edge, while its height may change to fit the current entry

#### Scenario: No valid placement
- **WHEN** the maximum panel has no non-overlapping position on the output
- **THEN** the system reports a placement error and hides the overlay instead of covering the region

#### Scenario: No capture feedback
- **WHEN** the overlay is visible and frames are captured for OCR
- **THEN** the captured region contains only game content and never the translation text

### Requirement: Persistent appearance settings
The system SHALL persist fixed panel width, maximum history slot count, previous-entry line capacity, font settings, colors, dimming, placeholder mode, padding, and corner radius. Placement mode, gap, and manual coordinates SHALL persist in the active game profile. Changes SHALL apply without restart and keep the overlay on the capture output. Panel height SHALL follow populated slots and rendered lines; the newest entry MAY exceed the configured line capacity when output space allows.

#### Scenario: Live style change
- **WHEN** the user changes the overlay font size or background opacity
- **THEN** the visible overlay updates immediately and the setting survives a restart

#### Scenario: Live history change
- **WHEN** the user changes the maximum number of history slots or the previous-line dimming
- **THEN** the visible panel updates immediately, keeps its anchor, and applies the new line capacity to previous entries while the newest entry still grows within the output-space budget

#### Scenario: Second monitor
- **WHEN** capture is configured on a non-primary monitor
- **THEN** the overlay appears on that monitor at the position saved for the active profile

#### Scenario: Profile switch
- **WHEN** the active profile changes to one with a different placement mode or manual position
- **THEN** the visible overlay moves to the new profile's position without restarting the application

#### Scenario: Restart restores the position
- **WHEN** the application restarts after a position was saved in the active profile
- **THEN** the overlay uses that saved placement and coordinates

### Requirement: Translation text rendering
The overlay SHALL shape Cyrillic and Latin text correctly, preserve intentional line breaks, wrap long translations, and keep text legible with a configurable background. Previous entries SHALL be capped at `slot_lines` and truncated with an ellipsis when they exceed it. The newest entry SHALL wrap fully and grow the panel; it SHALL truncate with an ellipsis only when no more output space is available. With no entry, the panel SHALL be hidden.

#### Scenario: Long translation
- **WHEN** a previous entry is wider than the configured slot
- **THEN** it wraps onto additional lines within `slot_lines` and remains within the monitor bounds

#### Scenario: Translation exceeds the slot
- **WHEN** a previous entry needs more lines than `slot_lines`
- **THEN** it is truncated with an ellipsis and the panel dimensions do not change because of that entry

#### Scenario: Current translation exceeds the line limit
- **WHEN** the newest entry needs more lines than `slot_lines`
- **THEN** it wraps to its full text and the panel grows without an ellipsis

#### Scenario: Current translation reaches the output limit
- **WHEN** the full current text cannot fit in the output space available to the panel
- **THEN** it is truncated with an ellipsis and the panel stays fully inside the output

#### Scenario: Empty translation
- **WHEN** a recognized line has no translation and no placeholder is configured, and no older line remains visible
- **THEN** the panel is hidden rather than showing an empty box

#### Scenario: Empty panel
- **WHEN** there is no current, previous, or pending line to display
- **THEN** the panel is hidden rather than showing an empty box

### Requirement: Dynamic panel height
The dialogue panel SHALL derive its height from populated dialogue slots and their rendered text lines. Empty history slots, unused line capacity, and trailing slot gaps SHALL NOT be rendered. The height SHALL range from one slot up to the maximum footprint of `history_slots + 1` slots at `slot_lines`; the newest entry MAY exceed that footprint within the output-space budget. The panel width SHALL remain derived from `max_width_px` and the output width.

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
- **THEN** later lines replace the oldest line without adding a slot, and the panel height follows the rendered current and history lines

#### Scenario: Long wrapped line
- **WHEN** the current translation wraps beyond `slot_lines`
- **THEN** the panel grows by the wrapped lines, no dialogue slot is added, and the panel stays inside the output

#### Scenario: Long previous line
- **WHEN** a previous translation needs more lines than `slot_lines`
- **THEN** only `slot_lines` lines are rendered for that entry and its overflow is ellipsized

#### Scenario: Width is stable
- **WHEN** the panel height changes
- **THEN** its width and horizontal position remain unchanged

#### Scenario: Panel hidden
- **WHEN** no dialogue line remains visible
- **THEN** the panel is hidden instead of showing an empty one-slot box

### Requirement: Reserved dialogue slots
The overlay SHALL assign a fixed slot to each recognized source line before its translation is available and SHALL display a configurable placeholder until the translation replaces it in place. Slots SHALL be ordered by recognition sequence, and a pending slot SHALL NOT be removed before its translation is displayed or the panel is hidden. A replacement SHALL NOT add, remove, or reorder slots; the panel height MAY change with the rendered line count.

#### Scenario: Pending line shows a placeholder
- **WHEN** a line has been recognized and its translation has not arrived
- **THEN** its slot shows the configured placeholder instead of being empty or omitted

#### Scenario: Translation fills the reserved slot
- **WHEN** the translation for a pending line arrives
- **THEN** it replaces the placeholder in the same slot without adding or removing slots, and the panel reflows only to fit the rendered text

#### Scenario: Multiple pending lines
- **WHEN** several lines are recognized before any translation completes
- **THEN** each receives a slot in recognition order and each shows its own placeholder

#### Scenario: Placeholder style
- **WHEN** the placeholder is configured as source text, dots, or none
- **THEN** the pending slot renders that placeholder style

#### Scenario: Pending slot survives newer lines
- **WHEN** a newer line is recognized while an older line is still pending
- **THEN** the older pending slot remains in the history and is not silently removed

### Requirement: Dialogue history
The overlay SHALL keep the newest line in the current slot and older lines in previous slots above it, dimming previous lines by a configurable amount. Empty history slots SHALL NOT be rendered as blank space, and the current slot SHALL stay at the bottom. The panel SHALL show at most `history_slots + 1` entries; the current entry MAY render more than `slot_lines` while previous entries remain capped. When capacity is exceeded, the oldest line SHALL leave from the top.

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
- **WHEN** the number of displayed entries exceeds the configured history capacity
- **THEN** the oldest line leaves from the top, all remaining lines keep their relative order, and no extra history slot is added

#### Scenario: Empty history slots
- **WHEN** fewer lines exist than the configured history capacity
- **THEN** only the occupied slots are rendered and the current line stays at the bottom of the panel

#### Scenario: Pending line in history
- **WHEN** a pending line moves from the current slot to a previous slot because a newer line was recognized
- **THEN** its translation still fills that previous slot when it arrives

#### Scenario: Current line exceeds the previous cap
- **WHEN** the current translation needs more lines than `slot_lines`
- **THEN** the current slot grows while previous slots remain capped

### Requirement: Overlay placement over the subtitle region
In `overlay` mode the panel SHALL be centered horizontally and vertically on the OCR region and MAY intersect it. The panel SHALL be clamped to the output. Its maximum height SHALL choose a stable center anchor; live height changes, including current-entry wrapping, SHALL keep the center anchor and remain inside the output.

#### Scenario: Centered over the region
- **WHEN** the placement mode is `overlay` and the panel fits on the output
- **THEN** the panel's horizontal and vertical centers match the OCR region's center and the panel may cover the region

#### Scenario: Panel growth
- **WHEN** the panel gains another populated slot in `overlay` mode
- **THEN** it grows around the region center and the panel stays fully inside the output

#### Scenario: Current line growth
- **WHEN** the current entry wraps to more lines in `overlay` mode
- **THEN** the panel grows around the fixed center and remains fully inside the output

#### Scenario: Near the output edge
- **WHEN** the OCR region is close to an output edge and the centered panel would leave the output
- **THEN** the panel is shifted inward just enough to stay fully visible

#### Scenario: Panel taller than the region
- **WHEN** the panel's maximum height exceeds the OCR region's height
- **THEN** the panel may extend above and below the region while remaining centered and inside the output

#### Scenario: Covering the region is not an error
- **WHEN** `overlay` mode is selected and the panel intersects the OCR region
- **THEN** the system does not report a placement error solely because the region is covered

#### Scenario: Content changes keep the center
- **WHEN** panel content changes without changing the populated slot count
- **THEN** the panel keeps the same center and horizontal position, while its height may change to fit the current entry

### Requirement: Manual overlay placement
In `manual` mode the saved logical output coordinate SHALL identify the top-left corner of the panel's maximum footprint. The live panel SHALL keep its bottom edge at that footprint's bottom and grow upward with populated slots and current-entry wrapping. If the footprint does not already overlap the OCR region, growth SHALL stop before entering it. A saved position that would leave the footprint outside the output SHALL be clamped so the footprint and the live panel remain fully visible.

#### Scenario: Saved position is used
- **WHEN** the active profile has a manual position and `manual` mode is selected
- **THEN** the maximum footprint's top-left corner is placed at that coordinate in logical output pixels and the live panel's bottom edge is placed at the footprint's bottom edge

#### Scenario: Newest line stays at the placed bottom
- **WHEN** a one-line manual panel is shown after the positioning session is confirmed
- **THEN** the line appears at the bottom edge of the placed maximum footprint instead of jumping to its top edge

#### Scenario: Growth from the bottom edge
- **WHEN** the panel gains another populated slot in `manual` mode
- **THEN** the bottom edge stays fixed and the panel grows upward

#### Scenario: Current growth above the footprint
- **WHEN** the current entry needs more lines than `slot_lines`
- **THEN** the bottom edge stays fixed and the panel grows upward above the maximum footprint top, within the output and the region boundary

#### Scenario: Growth from the top edge
- **WHEN** the panel already occupies the maximum footprint's full height and gains another populated slot in `manual` mode
- **THEN** the oldest line leaves from the top, the footprint's top and bottom edges stay fixed, and the panel does not move above the placed footprint

#### Scenario: Current growth stops at the region edge
- **WHEN** the maximum footprint is below the OCR region without overlapping it and the current entry would grow into the region
- **THEN** the panel stops at the region's bottom edge and the current text is truncated with an ellipsis

#### Scenario: Output becomes smaller
- **WHEN** the output resolution or scale changes so the saved position would place part of the maximum footprint outside the output
- **THEN** the footprint is clamped inward and the live panel remains fully visible inside the output

#### Scenario: Missing manual position
- **WHEN** a profile selects `manual` mode without usable coordinates
- **THEN** the system reports a configuration warning and falls back to `below` placement instead of drawing an unpositioned panel
