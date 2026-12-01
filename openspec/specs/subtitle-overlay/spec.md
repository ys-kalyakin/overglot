# subtitle-overlay Specification

## Purpose

Displays translations in a non-interactive panel above game windows without stealing input, either adjacent to or over the captured subtitle region, with positioning stored per game profile.

## Requirements

### Requirement: Overlay above normal windows
On a supported compositor the overlay SHALL render above normal and fullscreen game windows and SHALL remain visible until hidden by the application. If the compositor refuses the overlay, the system SHALL report the failure and SHALL NOT silently fall back to a normal window.

#### Scenario: Fullscreen game
- **WHEN** a game is fullscreen and a translation is shown
- **THEN** the overlay strip is visible above the game

#### Scenario: Overlay refused
- **WHEN** the compositor rejects the overlay surface
- **THEN** the system reports that the overlay is unavailable and does not present a normal window as a working overlay

### Requirement: Non-interactive overlay
The passive overlay SHALL NOT accept pointer, touch, or keyboard input, and all input SHALL pass to the window beneath it. A positioning session or the history reader MAY use a temporary fullscreen surface that accepts pointer and keyboard input; that surface SHALL exist only while the session is open and SHALL return input to the game when it closes.

#### Scenario: Click through
- **WHEN** the user clicks or drags over the overlay strip
- **THEN** the game receives the input and the overlay does not take focus

#### Scenario: Keyboard
- **WHEN** the overlay is visible
- **THEN** it never takes keyboard focus from the game

#### Scenario: Positioning session input
- **WHEN** the user opens the on-screen positioning session
- **THEN** that session receives pointer and keyboard input, and closing it restores input to the game without leaving the passive overlay interactive

#### Scenario: History reader input
- **WHEN** the user opens the history reader
- **THEN** the reader receives pointer and keyboard input, and closing it restores input to the game without leaving the passive overlay interactive

### Requirement: History reader coexistence

The passive overlay SHALL be hidden while the history reader is open and SHALL
remain non-interactive. When the reader closes, the system SHALL restore the
latest available overlay panel, or leave the overlay hidden when the pipeline
has no panel to show.

#### Scenario: Reader open hides the overlay
- **WHEN** the history reader opens while an overlay panel is visible
- **THEN** the passive overlay is hidden and only the reader is visible

#### Scenario: Close restores the panel
- **WHEN** the history reader closes and the pipeline still has an overlay panel to show
- **THEN** the latest available panel is shown again at its configured position

#### Scenario: Close with no panel
- **WHEN** the history reader closes and the pipeline has no overlay panel to show
- **THEN** the passive overlay stays hidden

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

### Requirement: Overlay lifecycle
The overlay SHALL be visible while the dialogue panel contains at least one current, previous, or pending line according to the active pacing policy and the configured history linger time. It SHALL NOT hide when a new source line replaces an older line. It SHALL hide immediately on pause, capture loss, overlay error, or application exit, and SHALL hide after the configured inactivity time when no line remains active.

#### Scenario: New line keeps the panel visible
- **WHEN** a new subtitle is recognized while an older translation is displayed
- **THEN** the panel remains visible, keeps the older translation in a previous slot, and reserves the current slot for the new line

#### Scenario: Pending line
- **WHEN** a line has been recognized but its translation is not ready
- **THEN** the panel remains visible and shows the pending placeholder in that line's reserved slot

#### Scenario: Pause
- **WHEN** the user pauses translation from the tray
- **THEN** the overlay is hidden immediately

#### Scenario: Capture lost
- **WHEN** the capture session ends or the monitor disappears
- **THEN** the overlay is hidden and no orphan surface remains on screen

#### Scenario: Application exit
- **WHEN** the application quits
- **THEN** the overlay surface is destroyed before the process exits

#### Scenario: Inactivity
- **WHEN** no current or pending line remains and the configured history linger time has elapsed
- **THEN** the panel is hidden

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

### Requirement: Identical adjacent translations from distinct lines
The overlay SHALL render every populated slot supplied in panel content, including adjacent slots whose normalized text is identical. It SHALL NOT merge or hide a populated slot solely because its text matches an adjacent slot. Pending placeholders SHALL keep their reserved slots.

#### Scenario: Distinct lines share translated text
- **WHEN** panel content contains two adjacent populated slots with identical normalized text for distinct dialogue lines
- **THEN** the overlay displays both rows in recognition order

#### Scenario: Identical placeholders stay reserved
- **WHEN** two adjacent pending rows both show the dots placeholder
- **THEN** both reserved slots remain displayed

### Requirement: Configurable overlay font family

The system SHALL persist an optional font family for overlay text. When unset, the overlay SHALL render with the system sans-serif default. When set, the overlay SHALL shape text with that installed family and SHALL apply a change to the visible overlay without restarting. If the family is unavailable or lacks a required glyph, the renderer SHALL fall back to system fonts and SHALL NOT drop the text.

#### Scenario: Default font family

- **WHEN** no overlay font family is configured
- **THEN** the overlay renders with the system sans-serif default

#### Scenario: Select an installed family

- **WHEN** the user selects an installed font family
- **THEN** the visible overlay uses that family immediately and the setting survives a restart

#### Scenario: Every rendered line uses the family

- **WHEN** a font family is configured
- **THEN** current, previous, and pending text in every populated slot use that family

#### Scenario: Missing glyph fallback

- **WHEN** the selected family does not contain a glyph required by the subtitle text
- **THEN** the renderer substitutes a system font for that glyph and still displays the full text

#### Scenario: Missing family fallback

- **WHEN** the configured family is not installed on the current system
- **THEN** the overlay still renders readable text with system fallback fonts instead of failing or showing blank slots

### Requirement: Non-blocking overlay updates

The overlay SHALL accept a content update without waiting for that update to be rendered. Capturing, recognition, translation, and status processing SHALL continue while the overlay renders. A render failure SHALL be reported through the application's status path and SHALL NOT terminate the overlay backend or the pipeline. Hide and destroy SHALL remain ordered with pending updates: a pending show SHALL be discarded by hide, and destroy SHALL complete before the call returns.

#### Scenario: Slow render does not block the caller
- **WHEN** an overlay update is accepted and rendering takes longer than a pipeline tick
- **THEN** the caller continues capture, recognition, translation, and status work without waiting for the render

#### Scenario: Render failure is reported asynchronously
- **WHEN** rendering an accepted panel fails
- **THEN** the error is reported through the status path and the overlay remains available for later updates

#### Scenario: Hide discards a pending update
- **WHEN** hide is requested while an accepted panel has not been rendered
- **THEN** the pending panel is discarded and the surface is hidden

#### Scenario: Destroy flushes and releases
- **WHEN** destroy is requested while an update is pending
- **THEN** the pending update does not keep the surface alive and destroy completes before the call returns

### Requirement: Latest-wins update coalescing

When several content updates are accepted before the renderer draws the next frame, the overlay SHALL render only the newest accepted panel and SHALL discard older panels before shaping. An older panel SHALL NOT be displayed after a newer panel has been accepted. The first update on an idle overlay SHALL begin rendering without waiting for a timer or an additional update.

#### Scenario: Burst of streamed updates
- **WHEN** several streamed panel updates arrive while the renderer is busy
- **THEN** the renderer performs at most one render for the burst and displays the newest panel

#### Scenario: No stale panel after a newer one
- **WHEN** a newer panel is accepted before an older panel is rendered
- **THEN** the older panel is discarded and is never displayed

#### Scenario: Idle overlay starts immediately
- **WHEN** the first update arrives while the overlay is idle
- **THEN** rendering starts without waiting for another event

### Requirement: Observable overlay rendering

The overlay system SHALL record the duration of each render and the number of updates coalesced or discarded because a newer panel superseded them. These values SHALL be exposed in the application's diagnostics and logging without requiring a debug build.

#### Scenario: Render duration is visible
- **WHEN** an overlay update is rendered
- **THEN** its render duration is available in diagnostics and logs

#### Scenario: Coalesced updates are counted
- **WHEN** one or more accepted panels are superseded before rendering
- **THEN** the superseded-update count is available in diagnostics and logs

### Requirement: Stale-free buffer reuse

When the overlay commits an accepted panel into a reused shared-memory buffer, the visible surface SHALL contain exactly that panel. A buffer MAY receive an incremental copy only when it already contains the panel that immediately precedes the accepted one; otherwise the overlay SHALL copy the whole panel. A reused buffer SHALL NOT contribute rows from an older panel to the visible frame.

#### Scenario: Unchanged history slot during a partial update

- **WHEN** the current panel changes one slot while another history slot keeps the same text
- **THEN** the committed surface shows the unchanged history slot once and the changed slot from the accepted panel

#### Scenario: Buffer from an older update is reused

- **WHEN** the only writable buffer contains a panel two or more updates older than the accepted panel
- **THEN** the overlay copies the whole accepted panel before committing and no older row remains visible

#### Scenario: Placeholder is replaced by a translation

- **WHEN** a dots placeholder in one slot is replaced by the translated text while a previous row stays unchanged
- **THEN** the committed surface shows the translation in that slot, without the dots or an old row from the reused buffer

#### Scenario: Row leaves the history

- **WHEN** an evicted row disappears from the accepted panel while another row stays in the same slot count
- **THEN** the committed surface does not show the evicted row from a reused buffer

### Requirement: Repaint after hide

After the overlay is hidden, the next show SHALL repaint the panel even when its content is identical to the last panel shown before the hide. Hiding SHALL invalidate the reusable render state that would otherwise treat an unchanged panel as needing no draw.

#### Scenario: Same panel after hide

- **WHEN** a panel is hidden and then shown again with identical content
- **THEN** the panel is visible again instead of leaving the transparent hidden buffer attached

#### Scenario: Updated panel after hide

- **WHEN** a panel is hidden and then a different panel is shown
- **THEN** the surface displays the new panel without relying on pixels left over from before the hide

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

### Requirement: Capture-safe overlapping placement
When the panel's maximum-height rectangle can intersect the OCR region in `overlay` or `manual` mode, the system SHALL exclude the overlay surface from the monitor capture used for OCR. If capture exclusion is unavailable or fails, the system SHALL NOT show a panel that covers the OCR region and SHALL report an actionable error.

#### Scenario: Exclusion available
- **WHEN** the overlay is placed over the OCR region and capture exclusion is active
- **THEN** the overlay remains visible, the captured frames contain only game content, and OCR never reads the translation text

#### Scenario: Exclusion unavailable
- **WHEN** the compositor cannot exclude the overlay and the configured mode would cover the OCR region
- **THEN** the system reports that overlapping placement requires capture exclusion and does not show the overlapping panel

#### Scenario: Exclusion is lost
- **WHEN** capture exclusion fails or is removed while an overlapping panel is visible
- **THEN** the system hides the panel before the next OCR sample and reports the failure

#### Scenario: Non-overlapping modes remain available
- **WHEN** capture exclusion is unavailable
- **THEN** `below` and `above` placement continue to work without overlap

#### Scenario: No translation feedback
- **WHEN** an overlapping panel is visible and frames are captured for OCR
- **THEN** the captured region contains only game content and never the translation text

### Requirement: On-screen positioning session
The system SHALL provide a fullscreen positioning session on the game output that draws the panel at its maximum footprint, lets the user drag it with the left pointer button, confirms with Enter or a double-click, and cancels with Esc or a right-click. It SHALL pause OCR frame forwarding, clamp the panel to the output, and save the confirmed footprint's top-left coordinate to the active profile as `manual` placement with the footprint's bottom edge as the live anchor.

#### Scenario: Open with a saved position
- **WHEN** the user opens the positioning session and the active profile has a manual position
- **THEN** the maximum footprint starts at that position on the game output

#### Scenario: Open without a saved position
- **WHEN** the user opens the positioning session and the active profile has no manual position
- **THEN** the maximum footprint starts at the position the current placement mode would use

#### Scenario: Preview fills the maximum footprint
- **WHEN** the positioning session draws its representative panel
- **THEN** every sample slot SHALL contain `slot_lines` representative lines so the rendered panel fills the outlined maximum footprint instead of only its top portion
- **AND** the rendered panel's bottom edge SHALL coincide with the footprint's bottom edge

#### Scenario: Drag and confirm
- **WHEN** the user drags the panel and presses Enter or double-clicks
- **THEN** the top-left coordinate is saved to the active profile, the profile switches to `manual`, and the overlay immediately uses the new position

#### Scenario: Confirmed anchor matches the live panel
- **WHEN** the positioning session closes after a confirmation
- **THEN** the live panel's bottom edge matches the confirmed maximum footprint's bottom edge and the newest line stays at that edge

#### Scenario: Cancel
- **WHEN** the user presses Esc or right-clicks during the positioning session
- **THEN** the previously saved position and placement mode are unchanged

#### Scenario: Clamped drag
- **WHEN** the user drags the panel past an output edge
- **THEN** the panel is clamped so it remains fully visible and the saved coordinate is the clamped one

#### Scenario: Capture forwarding is paused
- **WHEN** the positioning session is open
- **THEN** captured frames are not forwarded to OCR or translation until the session closes

#### Scenario: Positioning without a panel
- **WHEN** the positioning session is opened while no translation is displayed
- **THEN** it draws a representative panel so the position can still be chosen

#### Scenario: Output unavailable
- **WHEN** the game output or layer-shell is unavailable
- **THEN** the session does not open and the settings window reports an actionable error

#### Scenario: One session at a time
- **WHEN** a positioning session is already open and another open request arrives
- **THEN** no second session is created

#### Scenario: Input is restored
- **WHEN** the positioning session closes by confirming, cancelling, or failing
- **THEN** pointer and keyboard input return to the game and no positioning surface remains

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

### Requirement: Configurable overlay text alignment

The system SHALL persist one text alignment for overlay text and apply it to panel lines and in-place cards. Values SHALL be `left`, `center`, and `right`; the default SHALL be `left`. A change SHALL apply to the visible overlay without restart. An unknown stored value SHALL fall back to `left` with a warning.

#### Scenario: Default alignment

- **WHEN** the configuration has no `overlay.text_align` key
- **THEN** panel lines and in-place cards render left-aligned

#### Scenario: Panel lines follow the alignment

- **WHEN** the overlay is in panel mode and the alignment is `center` or `right`
- **THEN** every rendered line in current, previous, and pending slots uses that alignment
- **AND** wrapping, line caps, and panel width are unchanged

#### Scenario: In-place cards follow the alignment

- **WHEN** the overlay is in place and the alignment is `center` or `right`
- **THEN** the current card and the previous-phrase card use that alignment
- **AND** text that does not fit is still wrapped, shrunk, or ellipsized inside the card

#### Scenario: Live alignment change

- **WHEN** the user changes the alignment while the overlay is visible
- **THEN** the panel or in-place cards redraw with the new alignment without a restart

#### Scenario: Alignment survives restart

- **WHEN** the user selects an alignment and restarts the application
- **THEN** the overlay restores that alignment from the saved configuration

#### Scenario: Unknown stored alignment

- **WHEN** the configuration contains a value other than `left`, `center`, or `right`
- **THEN** the overlay renders left-aligned and reports a configuration warning
