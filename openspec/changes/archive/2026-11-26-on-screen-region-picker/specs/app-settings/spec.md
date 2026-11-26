# Spec Delta

## MODIFIED Requirements

### Requirement: Region picker

The settings UI SHALL let the user start the fullscreen on-screen region picker from the subtitle-region section and SHALL show the saved region, whether it is confirmed, whether a picker is running, and any picker error. The settings window SHALL NOT render a captured-frame preview or offer a still-screenshot fallback. A confirmed region SHALL be saved and used immediately; cancellation SHALL keep the previous region.

#### Scenario: Start on-screen selection

- **WHEN** the user chooses to select the subtitle region in settings
- **THEN** the fullscreen picker opens on the game monitor and the settings window no longer provides an in-window drawing surface

#### Scenario: Draw and confirm

- **WHEN** the user draws a rectangle over the live game and confirms
- **THEN** the region is saved, `setup.region_confirmed` is set, and the pipeline uses the region immediately

#### Scenario: Cancel

- **WHEN** the user cancels the on-screen picker
- **THEN** the previously saved region remains unchanged and settings reports the cancellation

#### Scenario: Picker unavailable

- **WHEN** on-screen selection cannot open because layer-shell or a target output is unavailable
- **THEN** settings shows an explanatory error and does not change the saved region

#### Scenario: No capture permission

- **WHEN** capture permission has not been granted and no capture is running
- **THEN** the on-screen picker still opens and a region can be selected

#### Scenario: No frame available

- **WHEN** capture permission has not been granted and no captured frame exists
- **THEN** the on-screen picker still opens and does not require a preview frame

### Requirement: Tray controls and status

The application SHALL provide a tray entry with pause or resume, select subtitle region, open settings, and quit actions, and SHALL expose the current status: capturing, translating, paused, or error. The status SHALL reflect the actual pipeline state.

#### Scenario: Pause and resume

- **WHEN** the user chooses pause and later resume from the tray
- **THEN** the status changes accordingly and the pipeline follows the pause and resume behavior

#### Scenario: Select subtitle region

- **WHEN** the user chooses to select the subtitle region from the tray
- **THEN** the on-screen picker opens on the game monitor and a confirmed region is saved and applied

#### Scenario: Error status

- **WHEN** capture, OCR, or translation fails
- **THEN** the tray status indicates an error and the cause is available from the application

#### Scenario: Quit

- **WHEN** the user quits from the tray
- **THEN** capture stops, requests are cancelled, and the overlay is removed

### Requirement: First-run setup

On first run the system SHALL guide the user through capture permission, on-screen region selection, language pair, and credential entry, and SHALL NOT start translation until the required items are complete. Region selection SHALL be available before capture permission is granted.

#### Scenario: Completed setup

- **WHEN** the user completes the required first-run steps
- **THEN** the pipeline can start automatically

#### Scenario: Incomplete setup

- **WHEN** a required step is skipped
- **THEN** the pipeline stays idle and the UI shows a checklist of what remains

#### Scenario: Region before permission

- **WHEN** the user selects a region during first run before granting capture
- **THEN** the region is saved and the checklist marks that step complete

## ADDED Requirements

### Requirement: Region picker entry points

The system SHALL let the user start the on-screen region picker from the settings region section, the first-run checklist, the tray, and an `overglot pick-region` command. When an instance is already running, the command SHALL be forwarded to that instance instead of starting a second picker.

#### Scenario: Command with a running instance

- **WHEN** `overglot pick-region` runs while the application is already running
- **THEN** the running instance opens the picker and the command exits successfully

#### Scenario: Command without a running instance

- **WHEN** `overglot pick-region` runs with no application instance
- **THEN** the command opens the picker directly and saves a confirmed region

#### Scenario: Picker already open

- **WHEN** another entry point requests the picker while it is already open
- **THEN** no second picker surface is created
