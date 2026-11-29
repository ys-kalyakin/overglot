# Spec Delta

## MODIFIED Requirements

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
