# app-settings Specification

## Purpose

Persists user configuration and lets the user choose the monitor, subtitle region, languages, context, appearance, and credentials.

## Requirements

### Requirement: Persistent configuration
The system SHALL persist configuration in a user-editable plain-text file under the XDG configuration directory and SHALL apply documented defaults for missing values. Invalid values SHALL be reported and replaced by defaults without preventing startup. Persisted settings SHALL include the dialogue advance mode, history slots, per-slot line capacity, placeholder mode, previous-line dimming, minimum visible time, minimum recognized-text length, and maximum concurrent translation requests.

#### Scenario: Restart
- **WHEN** the application restarts after a successful setup
- **THEN** the monitor, region, languages, provider settings, overlay appearance, advance mode, dialogue history settings, and minimum text length are restored

#### Scenario: Missing minimum text length
- **WHEN** an existing configuration file has no minimum recognized-text length
- **THEN** the system uses the default of 15 characters and reports no error

#### Scenario: Malformed configuration
- **WHEN** the configuration file cannot be parsed
- **THEN** the system reports the problem, starts with defaults, and preserves the invalid file for inspection

#### Scenario: Invalid value
- **WHEN** a setting is outside its supported range
- **THEN** the system reports the invalid value and uses the default instead of failing to start

### Requirement: Explicit dialogue advance mode
The settings UI SHALL expose an explicit dialogue advance mode with `manual` and `auto` values, SHALL persist it, and SHALL apply it to the running pipeline. When the value is unset, the system SHALL use `auto`. The system SHALL NOT infer or change the mode from observed subtitle timing.

#### Scenario: Select manual
- **WHEN** the user selects `manual`
- **THEN** the setting is saved and the panel stops auto-scrolling and forcing a minimum display time for subsequent lines

#### Scenario: Select auto
- **WHEN** the user selects `auto`
- **THEN** the setting is saved and subsequent lines use timed history advancement with a minimum visible time and a pending queue

#### Scenario: Unset mode
- **WHEN** the advance mode is absent from the configuration
- **THEN** the system uses `auto` and reports no error

#### Scenario: No automatic switching
- **WHEN** the observed subtitle timing would suggest a different mode
- **THEN** the system keeps the configured mode

#### Scenario: Apply while running
- **WHEN** the user changes the advance mode while capture is running
- **THEN** the new mode applies to subsequent lines without restarting the application

### Requirement: Dialogue panel and pacing settings
The settings UI SHALL expose the number of history slots, per-slot line capacity, placeholder mode (`source`, `dots`, or `none`), previous-line dimming, minimum visible time, minimum recognized-text length, and maximum concurrent translation requests. Values outside supported ranges SHALL be rejected or replaced by defaults, and valid changes SHALL apply without a restart where the pipeline can update live.

#### Scenario: History slots
- **WHEN** the user changes the number of history slots
- **THEN** the panel is laid out again with the new maximum height, keeps its region-facing edge, and shows only populated slots

#### Scenario: Placeholder mode
- **WHEN** the user changes the placeholder mode
- **THEN** pending slots use the new placeholder style

#### Scenario: Minimum text length
- **WHEN** the user changes the minimum recognized-text length
- **THEN** subsequent recognitions use the new threshold without restarting the application

#### Scenario: Concurrency
- **WHEN** the user changes the maximum concurrent translation requests
- **THEN** the new limit applies to subsequent scheduling without restarting the application

#### Scenario: Invalid value
- **WHEN** a dialogue setting is outside its supported range
- **THEN** the system reports the invalid value and uses the default instead of failing

### Requirement: Minimum recognized text length setting
The settings UI SHALL expose a minimum recognized-text length in characters with a default of 15 and a supported range of 0 through 100. A value of 0 SHALL disable filtering. The setting SHALL be persisted and applied to the running pipeline without a restart.

#### Scenario: Default value
- **WHEN** no minimum text length has been configured
- **THEN** the pipeline ignores recognized source text shorter than 15 characters

#### Scenario: Raise the threshold
- **WHEN** the user raises the threshold while capture is running
- **THEN** later OCR fragments below the new threshold are ignored without translating or displaying them

#### Scenario: Disable filtering
- **WHEN** the user sets the threshold to 0
- **THEN** every non-empty recognized text is eligible for translation and display

#### Scenario: Out-of-range value
- **WHEN** the configured threshold is outside 0 through 100
- **THEN** the system reports the invalid value and uses 15 instead

#### Scenario: Settings explanation
- **WHEN** the setting is displayed
- **THEN** the UI explains that a higher value filters OCR noise but can hide legitimate short lines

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
On first run the system SHALL guide the user through capture permission, on-screen region selection, language pair, credential entry, and OCR models in a dedicated Setup page. The Setup entry SHALL be visible only while at least one required item is incomplete. Translation SHALL NOT start until all required items are complete. Region selection SHALL be available before capture permission is granted.

#### Scenario: Completed setup
- **WHEN** the user completes the required first-run steps
- **THEN** the pipeline can start automatically, the Setup entry is hidden, and the Overview page reports that setup is complete

#### Scenario: Incomplete setup
- **WHEN** a required step is skipped
- **THEN** the pipeline stays idle and the Setup page shows a checklist of what remains

#### Scenario: Region before permission
- **WHEN** the user selects a region during first run before granting capture
- **THEN** the region is saved and the Setup checklist marks that step complete

### Requirement: Settings navigation
The settings window SHALL provide persistent navigation between Overview, Overlay, Translation, Capture, and Advanced sections. Every user-editable persisted setting SHALL remain reachable, and overlay appearance SHALL be a first-class page rather than a collapsed subsection of a technical section.

#### Scenario: Overlay is a first-class page
- **WHEN** the settings window opens
- **THEN** Overlay is visible in the navigation and selecting it shows the overlay appearance and behavior controls without expanding a technical section

#### Scenario: All settings remain reachable
- **WHEN** the user visits the navigation sections
- **THEN** every user-editable persisted overlay, dialogue, capture, translation, OCR, and credential setting has a control

#### Scenario: Narrow window
- **WHEN** the settings window is narrowed toward its minimum size
- **THEN** navigation remains usable and the content remains reachable without horizontal scrolling

### Requirement: Live overlay preview
The Overlay page SHALL show a live preview of the dialogue panel that matches the live overlay's layout, wrapping, truncation, dimming, placeholder, and color behavior. The preview SHALL use a stylized mock scene rather than captured screen content and SHALL update immediately when an overlay control changes.

#### Scenario: Style changes are immediate
- **WHEN** the user changes font size, width, color, padding, or corner radius
- **THEN** the preview reflects the new appearance before the settings are saved or the application is restarted

#### Scenario: History state
- **WHEN** the user changes the number of previous lines or the history dimming
- **THEN** the preview shows the configured number of previous lines with the configured dimming

#### Scenario: Pending state
- **WHEN** the user changes the pending placeholder mode
- **THEN** the preview shows the source text, dots, or nothing in the pending slot

#### Scenario: Placement
- **WHEN** the user selects above or below placement
- **THEN** the preview places the panel on that side of the mock subtitle region

#### Scenario: Preview without capture
- **WHEN** no capture permission, region, or running pipeline is available
- **THEN** the preview still renders with the mock scene

#### Scenario: Preview state controls
- **WHEN** the user toggles the preview's history or pending controls
- **THEN** the preview shows the corresponding dialogue state

### Requirement: Overlay presets and section reset
The Overlay page SHALL offer the presets `Default`, `Cinema`, `Compact`, and `High contrast`, each setting a coherent group of overlay appearance values within supported ranges. It SHALL offer a reset for each overlay control group and for the whole Overlay section. Presets and resets SHALL NOT change capture, translation, OCR, or credential settings.

#### Scenario: Apply a preset
- **WHEN** the user selects a preset
- **THEN** the overlay appearance controls and the preview update immediately, and the values persist through the normal save flow

#### Scenario: Manual edit after a preset
- **WHEN** the user changes a preset-controlled overlay value after selecting a preset
- **THEN** the preset indicator changes to `Custom`

#### Scenario: Section reset
- **WHEN** the user resets an overlay control group or the whole Overlay section
- **THEN** the affected values return to their defaults and the preview updates

#### Scenario: Unrelated settings are unchanged
- **WHEN** the user applies a preset or reset
- **THEN** capture, translation, OCR, and credential settings remain unchanged

### Requirement: Overlay control presentation
The Overlay page SHALL present appearance controls in intent-based groups with user-facing labels and short help text. Position, text size and color, panel width, padding and corners, history, dimming, and pending-placeholder controls SHALL be directly visible. Pipeline timing, concurrency, backend selection, and diagnostics SHALL be under Advanced.

#### Scenario: Appearance groups are visible
- **WHEN** the Overlay page is open
- **THEN** position, text, panel, history, pending, and behavior controls are present

#### Scenario: User-facing labels and help
- **WHEN** the user reads the overlay controls
- **THEN** labels describe the visible effect and history, dimming, and pending-placeholder controls include short explanatory help

#### Scenario: Technical settings stay in Advanced
- **WHEN** the user opens Advanced
- **THEN** pipeline timing, concurrency, backend, and diagnostic controls are available there and are not mixed into the Overlay page

### Requirement: Automatic save feedback and inline validation
The settings window SHALL automatically save valid edits after a short debounce and SHALL show a clear `Saved`, `Saving`, or error state. Validation errors SHALL be shown next to the affected setting. The window SHALL NOT require a separate Apply action and SHALL NOT show a Revert footer. An invalid draft SHALL leave the persisted configuration unchanged and SHALL block closing with an explanatory message.

#### Scenario: Auto-save
- **WHEN** the user changes a valid setting and pauses
- **THEN** the window reports `Saving` and then `Saved`, and the configuration file contains the new value

#### Scenario: Inline validation error
- **WHEN** a setting value is invalid
- **THEN** an error appears next to that setting and the previously persisted value remains in effect

#### Scenario: No Apply or Revert footer
- **WHEN** the settings window is open
- **THEN** no separate Apply now or Revert footer is shown

#### Scenario: Closing with an invalid draft
- **WHEN** the user closes the window while an invalid draft is present
- **THEN** closing is cancelled and an explanatory message tells the user what to fix

#### Scenario: Save failure
- **WHEN** the configuration cannot be written
- **THEN** the window shows an error state and the previous configuration file remains unchanged
