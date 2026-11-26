# Spec Delta

## MODIFIED Requirements

### Requirement: Subtitle region selection

The system SHALL let the user select a non-empty rectangular subtitle region directly on the live game output through the on-screen picker, without requiring an active capture session or portal permission, and SHALL persist that region relative to the captured monitor so it applies after restart and after the monitor resolution changes.

#### Scenario: First region selection

- **WHEN** the user opens the on-screen picker over the live game and confirms a rectangle
- **THEN** the region is saved and used for subsequent frames

#### Scenario: Selection without capture

- **WHEN** the user selects a region before granting capture permission or while capture is stopped
- **THEN** the region is saved and becomes effective when capture starts

#### Scenario: Resolution change

- **WHEN** the selected monitor changes resolution or scale
- **THEN** the saved region maps proportionally onto the new frame and remains within the monitor bounds

#### Scenario: Invalid region

- **WHEN** the selected rectangle is empty, smaller than the minimum supported size, or outside the output
- **THEN** the system rejects it with an explanatory message and keeps the previous valid region
