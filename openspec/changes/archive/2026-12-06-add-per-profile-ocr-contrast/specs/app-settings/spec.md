# Spec Delta

## ADDED Requirements

### Requirement: Per-profile OCR contrast setting
The settings UI SHALL expose an OCR contrast-enhancement toggle in the Profiles section, persist it in the active game profile, and apply it to the running pipeline without restarting or reloading OCR models. It SHALL default to off when the active profile does not set it. The UI SHALL explain that the setting helps light text on busy backgrounds and may add false detections.

#### Scenario: Toggle is available
- **WHEN** the user opens the Profiles section
- **THEN** an OCR contrast toggle is shown with help text and its value matches the active profile or the global default

#### Scenario: Enable for the active profile
- **WHEN** the user enables OCR contrast
- **THEN** the setting is saved in the active profile and subsequent OCR passes use contrast-normalized input without restarting

#### Scenario: Disable for the active profile
- **WHEN** the user disables OCR contrast
- **THEN** subsequent OCR passes use the raw captured frame and the other profiles are unchanged

#### Scenario: Unset value
- **WHEN** the active profile file has no OCR contrast value
- **THEN** the toggle shows off, OCR uses raw input, and no error is reported

#### Scenario: Profile switch
- **WHEN** the active profile changes
- **THEN** the toggle and the OCR input preprocessing follow the new profile without restarting the application

#### Scenario: Restart restores the selection
- **WHEN** the application restarts after the toggle was saved in the active profile
- **THEN** the control shows the saved value and OCR uses it

#### Scenario: Global tuning is not edited
- **WHEN** the user changes the per-profile OCR contrast toggle
- **THEN** the global OCR confidence, minimum character count, thread count, and detector side limit remain unchanged

#### Scenario: Help explains the tradeoff
- **WHEN** the toggle is displayed
- **THEN** the help text states that it normalizes grayscale contrast for light text on busy backgrounds and may add false detections
