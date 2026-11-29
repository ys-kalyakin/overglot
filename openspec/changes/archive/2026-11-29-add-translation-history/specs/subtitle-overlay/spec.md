# Spec Delta

## MODIFIED Requirements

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

## ADDED Requirements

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
