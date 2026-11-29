# Spec Delta

## MODIFIED Requirements

### Requirement: Manual overlay placement
In `manual` mode the saved logical output coordinate SHALL identify the top-left corner of the panel's maximum footprint. The live panel SHALL keep its bottom edge at that footprint's bottom and grow upward as populated slots are added. The panel MAY intersect the OCR region. A saved position that would leave the maximum footprint outside the output SHALL be clamped so the footprint and the live panel remain fully visible.

#### Scenario: Saved position is used
- **WHEN** the active profile has a manual position and `manual` mode is selected
- **THEN** the maximum footprint's top-left corner is placed at that coordinate in logical output pixels and the live panel's bottom edge is placed at the footprint's bottom edge

#### Scenario: Newest line stays at the placed bottom
- **WHEN** a one-line manual panel is shown after the positioning session is confirmed
- **THEN** the line appears at the bottom edge of the placed maximum footprint instead of jumping to its top edge

#### Scenario: Growth from the bottom edge
- **WHEN** the panel gains another populated slot in `manual` mode
- **THEN** the bottom edge stays fixed and the panel grows upward

#### Scenario: Growth from the top edge
- **WHEN** the panel already occupies the maximum footprint's full height and gains another populated slot in `manual` mode
- **THEN** the oldest line leaves from the top, the footprint's top and bottom edges stay fixed, and the panel does not move above the placed footprint

#### Scenario: Output becomes smaller
- **WHEN** the output resolution or scale changes so the saved position would place part of the maximum footprint outside the output
- **THEN** the footprint is clamped inward and the live panel remains fully visible inside it

#### Scenario: Missing manual position
- **WHEN** a profile selects `manual` mode without usable coordinates
- **THEN** the system reports a configuration warning and falls back to `below` placement instead of drawing an unpositioned panel

### Requirement: On-screen positioning session
The system SHALL provide a fullscreen positioning session on the game output that draws the panel at its maximum footprint, lets the user drag it with the left pointer button, confirms with Enter or a double-click, and cancels with Esc or a right-click. It SHALL pause OCR frame forwarding, clamp the panel to the output, and save the confirmed footprint's top-left coordinate to the active profile as `manual` placement with the footprint's bottom edge as the live anchor.

#### Scenario: Open with a saved position
- **WHEN** the user opens the positioning session and the active profile has a manual position
- **THEN** the maximum footprint starts at that position on the game output

#### Scenario: Open without a saved position
- **WHEN** the user opens the positioning session and the active profile has no manual position
- **THEN** the maximum footprint starts at the position the current placement mode would use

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
