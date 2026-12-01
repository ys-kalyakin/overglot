# Spec Delta

## ADDED Requirements

### Requirement: In-place line grouping control

The Overlay page SHALL expose an in-place line grouping control with the choices `nearby` and `background`, plus help text explaining that `background` keeps separate bubbles, name tabs, and other distinct plates apart. The control SHALL appear only while the overlay mode is in-place, SHALL persist the selection in the active profile, and SHALL apply it to the running pipeline without a restart. A stored value that cannot be parsed SHALL fall back to `background` with a warning.

#### Scenario: Control visible in in-place mode

- **WHEN** the overlay mode is in-place
- **THEN** the line grouping control appears in the in-place controls of the Overlay page
- **AND** its current value matches the active profile or the global default

#### Scenario: Control hidden in panel mode

- **WHEN** the overlay mode is panel
- **THEN** the line grouping control is not shown

#### Scenario: Help explains the difference

- **WHEN** the user reads the control
- **THEN** the help text states that `nearby` merges any close stacked lines and `background` merges only lines on one visible plate

#### Scenario: Switch applies live

- **WHEN** the user switches the grouping mode while the pipeline is running
- **THEN** the running pipeline uses the new mode for the next OCR result without a restart

#### Scenario: Selection is saved

- **WHEN** the user changes the grouping mode
- **THEN** the selection is saved in the active profile through the normal save flow

#### Scenario: Unknown stored value

- **WHEN** the profile or global configuration contains an unknown grouping value
- **THEN** the application uses `background` and reports a warning
