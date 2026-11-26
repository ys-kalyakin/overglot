# Spec Delta

## Purpose

Persists user configuration and lets the user choose the monitor, subtitle region, languages, context, appearance, and credentials.

## ADDED Requirements

### Requirement: Persistent configuration
The system SHALL persist configuration in a user-editable plain-text file under the XDG configuration directory and SHALL apply documented defaults for missing values. Invalid values SHALL be reported and replaced by defaults without preventing startup.

#### Scenario: Restart
- **WHEN** the application restarts after a successful setup
- **THEN** the monitor, region, languages, provider settings, and overlay appearance are restored

#### Scenario: Malformed configuration
- **WHEN** the configuration file cannot be parsed
- **THEN** the system reports the problem, starts with defaults, and preserves the invalid file for inspection

#### Scenario: Invalid value
- **WHEN** a setting is outside its supported range
- **THEN** the system reports the invalid value and uses the default instead of failing to start

### Requirement: Region picker
The settings UI SHALL display a recent captured frame and let the user draw and adjust the subtitle rectangle, SHALL enforce a minimum size, and SHALL keep the previous region when the picker is cancelled.

#### Scenario: Draw and confirm
- **WHEN** the user draws a rectangle on the preview frame and confirms
- **THEN** the region is saved and immediately used by the pipeline

#### Scenario: Cancel
- **WHEN** the user closes the picker without confirming
- **THEN** the previously saved region remains unchanged

#### Scenario: No frame available
- **WHEN** capture permission has not been granted and no preview frame exists
- **THEN** the picker explains that capture must be enabled first and does not allow saving a region

### Requirement: Language and context settings
The system SHALL let the user choose the source mode (`auto`, `ja`, `en`), the target language, defaulting to Russian, the context size, and free-text game information. Changes SHALL apply to subsequent translations and SHALL invalidate the translation cache.

#### Scenario: Target language change
- **WHEN** the user changes the target language
- **THEN** the cache is cleared and subsequent subtitles are translated into the new language

#### Scenario: Game information
- **WHEN** the user provides a game description or glossary
- **THEN** it is included in subsequent translation requests

### Requirement: Credential handling
The system SHALL read the provider credential from the environment or the configuration and SHALL NOT display it in full, log it, or include it in diagnostics.

#### Scenario: Environment credential
- **WHEN** the credential is provided through the environment
- **THEN** the system uses it without requiring it in the configuration file

#### Scenario: Diagnostics redaction
- **WHEN** settings or diagnostics are displayed or exported
- **THEN** the credential value is masked or omitted

### Requirement: OCR model management
The settings UI SHALL show OCR model state (missing, downloading, ready, error), allow download or repair, and allow removal to free disk space. Removal SHALL disable OCR until models are available again.

#### Scenario: Download with progress
- **WHEN** the user requests an OCR model download
- **THEN** progress and failures are shown and OCR becomes available only after verification

#### Scenario: Remove models
- **WHEN** the user removes OCR models
- **THEN** disk space is freed, OCR is disabled, and the UI explains how to restore it

#### Scenario: Repair
- **WHEN** a model is missing or corrupt
- **THEN** the user can trigger a repair that replaces it and re-enables OCR after verification

### Requirement: Tray controls and status
The application SHALL provide a tray entry with pause or resume, open settings, and quit actions, and SHALL expose the current status: capturing, translating, paused, or error. The status SHALL reflect the actual pipeline state.

#### Scenario: Pause and resume
- **WHEN** the user chooses pause and later resume from the tray
- **THEN** the status changes accordingly and the pipeline follows the pause and resume behavior

#### Scenario: Error status
- **WHEN** capture, OCR, or translation fails
- **THEN** the tray status indicates an error and the cause is available from the application

#### Scenario: Quit
- **WHEN** the user quits from the tray
- **THEN** capture stops, requests are cancelled, and the overlay is removed

### Requirement: First-run setup
On first run the system SHALL guide the user through capture permission, region selection, language pair, and credential entry, and SHALL NOT start translation until the required items are complete.

#### Scenario: Completed setup
- **WHEN** the user completes the required first-run steps
- **THEN** the pipeline can start automatically

#### Scenario: Incomplete setup
- **WHEN** a required step is skipped
- **THEN** the pipeline stays idle and the UI shows a checklist of what remains
