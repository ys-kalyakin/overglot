# Spec Delta

## ADDED Requirements

### Requirement: Translation style setting

The Translation settings page SHALL provide a translation-style selector containing every built-in preset, with user-facing labels and a short description of the selected style. The setting SHALL be saved in the active game profile, SHALL default to `neutral` when absent, and a valid change SHALL apply without restarting the application. The UI SHALL NOT provide free-form style or system-prompt editing.

#### Scenario: Selector contents

- **WHEN** the user opens the Translation page
- **THEN** the style selector offers every built-in preset, marks the current selection, and describes its intended tone

#### Scenario: Missing style uses neutral

- **WHEN** the active profile has no saved translation style
- **THEN** the selector shows `neutral`, translation uses the current neutral behavior, and no error is reported

#### Scenario: Select a style

- **WHEN** the user selects a different style
- **THEN** the change is auto-saved to the active profile and subsequent translations use it without restarting

#### Scenario: Style is profile-scoped

- **WHEN** the user selects `fantasy` for one profile and switches to another profile with `military`
- **THEN** the second profile's style applies and the first profile's selection is unchanged

#### Scenario: Restore after restart

- **WHEN** the application restarts after a style was saved in the active profile
- **THEN** the selector and subsequent translations use that saved style

#### Scenario: Invalid persisted style

- **WHEN** the profile file contains an unrecognized style value
- **THEN** the system reports a configuration warning, uses `neutral`, and does not prevent startup

#### Scenario: No free-form style editing

- **WHEN** the user views the translation-style controls
- **THEN** only built-in presets are offered and there is no editable prompt or custom-instruction field
