# Spec Delta

## MODIFIED Requirements

### Requirement: Tray controls and status
The application SHALL provide a tray entry with pause or resume, select subtitle region, position overlay, open translation history, a Profiles submenu, open settings, and quit actions, and SHALL expose the current status: capturing, translating, paused, or error, plus the active profile. The status SHALL reflect the actual pipeline state. Tray actions, status, and tooltip SHALL be presented in the resolved interface language.

#### Scenario: Pause and resume
- **WHEN** the user chooses pause and later resume from the tray
- **THEN** the status changes accordingly and the pipeline follows the pause and resume behavior

#### Scenario: Select subtitle region
- **WHEN** the user chooses to select the subtitle region from the tray
- **THEN** the on-screen picker opens on the game monitor and a confirmed region is saved to the active profile and applied

#### Scenario: Position overlay
- **WHEN** the user chooses to position the overlay from the tray
- **THEN** the on-screen positioning session opens on the game monitor and a confirmed position is saved to the active profile and applied

#### Scenario: Translation history
- **WHEN** the user chooses the translation-history action from the tray
- **THEN** the fullscreen history reader opens on the game monitor, or closes when it is already open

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
