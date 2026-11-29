# Spec Delta

## ADDED Requirements

### Requirement: Global interface language setting
The system SHALL persist a global interface-language setting in the `[ui]` section of the global configuration with the values `system`, `ru`, and `en`. The setting SHALL default to `system` when missing and SHALL be independent of game profiles. The settings window SHALL expose a labeled selector on the Overview page and SHALL save a valid selection through the normal debounced save flow. An unrecognized persisted value SHALL produce a warning and fall back to `system`.

#### Scenario: Selector location and contents
- **WHEN** the user opens the Overview page
- **THEN** a visible interface-language selector offers System, Russian, and English and marks the saved value

#### Scenario: Save a selection
- **WHEN** the user selects a language and pauses
- **THEN** the window reports `Saved` and the global configuration contains `[ui].language` with the selected value

#### Scenario: Apply immediately
- **WHEN** the user changes the interface language
- **THEN** the open settings window and the running tray use the new language without restarting the application

#### Scenario: Global scope
- **WHEN** the user edits the interface language
- **THEN** the UI indicates that the setting is global and it is not written to the active game profile

#### Scenario: Profile switch keeps the language
- **WHEN** the active profile changes
- **THEN** the interface language stays at the global value and no profile file receives a language key

#### Scenario: Missing setting
- **WHEN** the global configuration has no `[ui]` section or no `language` key
- **THEN** the selector shows System, the locale is used, and no error is reported

#### Scenario: Unrecognized setting
- **WHEN** the global configuration stores an unsupported interface-language value
- **THEN** the selector shows System, a configuration warning names the field, and startup continues

## MODIFIED Requirements

### Requirement: Tray controls and status
The application SHALL provide a tray entry with pause or resume, select subtitle region, position overlay, a Profiles submenu, open settings, and quit actions, and SHALL expose the current status: capturing, translating, paused, or error, plus the active profile. The status SHALL reflect the actual pipeline state. Tray actions, status, and tooltip SHALL be presented in the resolved interface language.

#### Scenario: Pause and resume
- **WHEN** the user chooses pause and later resume from the tray
- **THEN** the status changes accordingly and the pipeline follows the pause and resume behavior

#### Scenario: Select subtitle region
- **WHEN** the user chooses to select the subtitle region from the tray
- **THEN** the on-screen picker opens on the game monitor and a confirmed region is saved to the active profile and applied

#### Scenario: Position overlay
- **WHEN** the user chooses to position the overlay from the tray
- **THEN** the on-screen positioning session opens on the game monitor and a confirmed position is saved to the active profile and applied

#### Scenario: Select profile
- **WHEN** the user chooses a profile from the tray's Profiles submenu
- **THEN** the profile becomes active, the submenu marks it, and the status shows its name

#### Scenario: Error status
- **WHEN** capture, OCR, or translation fails
- **THEN** the tray status indicates an error and the cause is available from the application

#### Scenario: Quit
- **WHEN** the user quits from the tray
- **THEN** capture stops, requests are cancelled, and the overlay is removed

#### Scenario: Tray language change
- **WHEN** the user changes the interface language while the runtime is running
- **THEN** tray actions, status, and tooltip update to the new language without restarting the runtime

#### Scenario: Tray status matches settings
- **WHEN** the same pipeline status is shown in the tray and the settings window
- **THEN** both display the same localized label for the resolved interface language and the underlying status identifier is unchanged

#### Scenario: Localization does not alter actions
- **WHEN** the user selects a tray action in either language
- **THEN** the same control command is sent as before and the action behavior is unchanged
