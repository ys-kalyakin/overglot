# Spec Delta

## ADDED Requirements

### Requirement: Overlay display mode control

The Overlay settings page SHALL provide a per-profile choice between `panel` and
`in_place`. It SHALL show the effective mode, save changes automatically, and fall back
to `panel` with an inline warning for invalid stored values. When in-place is active,
panel-only controls SHALL be disabled or clearly marked unavailable.

#### Scenario: Select in-place mode

- **WHEN** the user selects in-place mode for the active profile
- **THEN** the profile is saved with in-place mode
- **AND** the preview switches to the in-place layout

#### Scenario: Panel-only controls

- **WHEN** in-place mode is active
- **THEN** placement, gap, manual coordinates, history slots, slot lines, previous
  dimming, and pending placeholder controls are disabled or marked unavailable
- **AND** they cannot be used to create a misleading panel configuration

#### Scenario: Legacy profile

- **WHEN** the active profile has no stored mode
- **THEN** panel mode is shown as selected

#### Scenario: Invalid stored mode

- **WHEN** the active profile contains an unsupported mode value
- **THEN** panel mode is shown as effective
- **AND** an inline warning reports the invalid value

### Requirement: In-place overlay preview

The settings preview SHALL show a mock in-place layout with opaque translated blocks
when in-place mode is selected. It SHALL not capture the screen, SHALL reflect the
current font, text color, and background, and SHALL not show panel history or
placement guides.

#### Scenario: Mock in-place preview

- **WHEN** in-place mode is selected
- **THEN** the preview shows translated blocks over a mock scene
- **AND** no screen capture is performed

#### Scenario: Appearance updates

- **WHEN** the font, text color, or background changes
- **THEN** the in-place preview updates immediately

#### Scenario: Return to panel preview

- **WHEN** the user switches back to panel mode
- **THEN** the panel preview returns

#### Scenario: No panel-only elements

- **WHEN** the in-place preview is shown
- **THEN** it does not show previous entries, pending placeholders, history controls,
  or placement guides
