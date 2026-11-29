# Spec Delta

## MODIFIED Requirements

### Requirement: Non-interactive overlay
The passive overlay SHALL NOT accept pointer, touch, or keyboard input, and all input SHALL pass to the window beneath it. A positioning session MAY use a temporary fullscreen surface that accepts pointer and keyboard input; that surface SHALL exist only while the session is open and SHALL return input to the game when it closes.

#### Scenario: Click through
- **WHEN** the user clicks or drags over the overlay strip
- **THEN** the game receives the input and the overlay does not take focus

#### Scenario: Keyboard
- **WHEN** the overlay is visible
- **THEN** it never takes keyboard focus from the game

#### Scenario: Positioning session input
- **WHEN** the user opens the on-screen positioning session
- **THEN** that session receives pointer and keyboard input, and closing it restores input to the game without leaving the passive overlay interactive

### Requirement: Non-overlapping placement
The `below` and `above` modes SHALL place the panel outside the OCR region. The side SHALL be chosen from the panel's maximum dimensions so it cannot switch while the history grows. While the height changes, the region-facing edge SHALL stay fixed: top for `below`, bottom for `above`. When the maximum panel fits on neither side, the system SHALL report a configuration error.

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
The system SHALL persist the fixed panel width, maximum history slot count, per-slot line capacity, font family, font size, text color, background opacity, previous-line dimming, placeholder mode, padding, and corner radius. Placement mode, gap, and manual coordinates SHALL be persisted in the active game profile. Changes SHALL apply without restarting the application and SHALL keep the overlay on the same output as the capture. The panel height SHALL be derived from the populated history slots and their rendered lines within the configured maximum.

#### Scenario: Live style change
- **WHEN** the user changes the overlay font size or background opacity
- **THEN** the visible overlay updates immediately and the setting survives a restart

#### Scenario: Live history change
- **WHEN** the user changes the maximum number of history slots or the previous-line dimming
- **THEN** the visible panel updates immediately, keeps its anchor, and never exceeds the new maximum height

#### Scenario: Second monitor
- **WHEN** capture is configured on a non-primary monitor
- **THEN** the overlay appears on that monitor at the position saved for the active profile

#### Scenario: Profile switch
- **WHEN** the active profile changes to one with a different placement mode or manual position
- **THEN** the visible overlay moves to the new profile's position without restarting the application

#### Scenario: Restart restores the position
- **WHEN** the application restarts after a position was saved in the active profile
- **THEN** the overlay uses that saved placement and coordinates

## ADDED Requirements

### Requirement: Overlay placement over the subtitle region
In `overlay` mode the panel SHALL be centered horizontally and vertically on the OCR region and MAY intersect it. The panel SHALL be clamped to the output. Its maximum height SHALL be used to choose a stable center anchor so growth stays centered on the region and never exceeds the output.

#### Scenario: Centered over the region
- **WHEN** the placement mode is `overlay` and the panel fits on the output
- **THEN** the panel's horizontal and vertical centers match the OCR region's center and the panel may cover the region

#### Scenario: Panel growth
- **WHEN** the panel gains another populated slot in `overlay` mode
- **THEN** it grows around the region center and the panel stays fully inside the output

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
- **THEN** the panel keeps the same size, center, and position

### Requirement: Manual overlay placement
In `manual` mode the panel's top-left corner SHALL be the active profile's saved logical output coordinate. The panel MAY intersect the OCR region and SHALL grow downward from that top edge. A saved position that would leave the panel outside the output SHALL be clamped so the panel remains fully visible.

#### Scenario: Saved position is used
- **WHEN** the active profile has a manual position and `manual` mode is selected
- **THEN** the panel's top-left corner is placed at that coordinate in logical output pixels

#### Scenario: Growth from the top edge
- **WHEN** the panel gains another populated slot in `manual` mode
- **THEN** the top edge stays fixed and the panel grows downward

#### Scenario: Output becomes smaller
- **WHEN** the output resolution or scale changes so the saved position would place part of the panel outside the output
- **THEN** the panel is clamped inward until it is fully visible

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
The system SHALL provide a fullscreen positioning session on the game output that draws the panel at its maximum footprint, lets the user drag it with the left pointer button, confirms with Enter or a double-click, and cancels with Esc or a right-click. It SHALL pause OCR frame forwarding, clamp the panel to the output, and save the confirmed top-left coordinate to the active profile as `manual` placement.

#### Scenario: Open with a saved position
- **WHEN** the user opens the positioning session and the active profile has a manual position
- **THEN** the panel starts at that position on the game output

#### Scenario: Open without a saved position
- **WHEN** the user opens the positioning session and the active profile has no manual position
- **THEN** the panel starts at the position the current placement mode would use

#### Scenario: Drag and confirm
- **WHEN** the user drags the panel and presses Enter or double-clicks
- **THEN** the top-left coordinate is saved to the active profile, the profile switches to `manual`, and the overlay immediately uses the new position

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
