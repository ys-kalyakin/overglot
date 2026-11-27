# Spec Delta

## MODIFIED Requirements

### Requirement: Persistent configuration
The system SHALL persist global configuration and named game profiles in user-editable TOML files under the XDG configuration directory and SHALL apply documented defaults for missing values. The active profile SHALL be persisted in the global configuration. Invalid values SHALL be reported and replaced by defaults without preventing startup. Persisted settings SHALL include the dialogue advance mode, history slots, per-slot line capacity, placeholder mode, previous-line dimming, minimum visible time, minimum recognized-text length, maximum concurrent translation requests, translation endpoint, model, streaming enablement, settle time, and growth settle time.

#### Scenario: Restart
- **WHEN** the application restarts after a successful setup
- **THEN** the active profile, monitor, region, languages, provider settings, overlay appearance, advance mode, dialogue history settings, and minimum text length are restored

#### Scenario: Missing minimum text length
- **WHEN** an existing configuration file has no minimum recognized-text length
- **THEN** the system uses the default of 15 characters and reports no error

#### Scenario: Malformed configuration
- **WHEN** the configuration file cannot be parsed
- **THEN** the system reports the problem, starts with defaults, and preserves the invalid file for inspection

#### Scenario: Invalid value
- **WHEN** a setting is outside its supported range
- **THEN** the system reports the invalid value and uses the default instead of failing to start

#### Scenario: Legacy provider section
- **WHEN** an existing configuration uses the legacy DeepSeek provider section
- **THEN** its values are read and applied, and a later save writes the generic provider section

#### Scenario: Missing provider settings
- **WHEN** no translation endpoint is configured
- **THEN** the DeepSeek preset and its default model are used

#### Scenario: Invalid profile file
- **WHEN** a profile file cannot be parsed
- **THEN** the system reports the problem, does not prevent startup, and keeps the other profiles usable

### Requirement: Explicit dialogue advance mode
The settings UI SHALL expose an explicit dialogue advance mode with `manual` and `auto` values, SHALL persist it in the active game profile, and SHALL apply it to the running pipeline. When the value is unset, the system SHALL use `auto`. The system SHALL NOT infer or change the mode from observed subtitle timing.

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

#### Scenario: Profile switch
- **WHEN** the active profile changes
- **THEN** the new profile's advance mode applies to subsequent lines without restarting the application

### Requirement: Region picker

The settings UI SHALL let the user start the fullscreen on-screen region picker from the subtitle-region section and SHALL show the saved region, whether it is confirmed, whether a picker is running, and any picker error. The settings window SHALL NOT render a captured-frame preview or offer a still-screenshot fallback. A confirmed region SHALL be saved into the active profile and used immediately; cancellation SHALL keep the previous region.

#### Scenario: Start on-screen selection

- **WHEN** the user chooses to select the subtitle region in settings
- **THEN** the fullscreen picker opens on the game monitor and the settings window no longer provides an in-window drawing surface

#### Scenario: Draw and confirm

- **WHEN** the user draws a rectangle over the live game and confirms
- **THEN** the active profile's region is saved, the profile's `setup.region_confirmed` is set, and the pipeline uses the region immediately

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

#### Scenario: Profile isolation

- **WHEN** the user confirms a region for the active profile
- **THEN** another profile's saved region is unchanged

### Requirement: Language and context settings
The system SHALL let the user choose the per-profile source mode (`auto`, `ja`, `en`), target language (default Russian), and free-text game information, and the global context size. Changes SHALL apply to subsequent translations, and per-profile values SHALL apply to the active profile. Cache entries SHALL be separated by the active context instead of requiring the cache to be cleared.

#### Scenario: Target language change
- **WHEN** the user changes the active profile's target language
- **THEN** subsequent subtitles are translated into the new language and the cache is not cleared

#### Scenario: Game information
- **WHEN** the user provides a game description or glossary for the active profile
- **THEN** it is included in subsequent translation requests for that profile

#### Scenario: Context size
- **WHEN** the user changes the global context size
- **THEN** subsequent requests use the new size, the cache is not cleared, and earlier entries remain available

#### Scenario: Profile switch
- **WHEN** the active profile changes
- **THEN** the new profile's languages and game information apply without restarting the application

### Requirement: Tray controls and status
The application SHALL provide a tray entry with pause or resume, select subtitle region, a Profiles submenu, open settings, and quit actions, and SHALL expose the current status: capturing, translating, paused, or error, plus the active profile. The status SHALL reflect the actual pipeline state.

#### Scenario: Pause and resume
- **WHEN** the user chooses pause and later resume from the tray
- **THEN** the status changes accordingly and the pipeline follows the pause and resume behavior

#### Scenario: Select subtitle region
- **WHEN** the user chooses to select the subtitle region from the tray
- **THEN** the on-screen picker opens on the game monitor and a confirmed region is saved to the active profile and applied

#### Scenario: Select profile
- **WHEN** the user chooses a profile from the tray's Profiles submenu
- **THEN** the profile becomes active, the submenu marks it, and the status shows its name

#### Scenario: Error status
- **WHEN** capture, OCR, or translation fails
- **THEN** the tray status indicates an error and the cause is available from the application

#### Scenario: Quit
- **WHEN** the user quits from the tray
- **THEN** capture stops, requests are cancelled, and the overlay is removed

### Requirement: First-run setup
On first run and whenever a profile with an incomplete setup becomes active, the system SHALL guide the user through capture permission, on-screen region selection, language pair, translation provider selection, optional credential entry, and OCR models in a dedicated Setup page. Capture permission, credential, and OCR models are global; region and language pair are per profile. The Setup entry SHALL be visible only while at least one required item is incomplete. Translation SHALL NOT start until all required items for the active profile are complete. A credential-free local endpoint SHALL NOT require a key. Region selection SHALL be available before capture permission is granted.

#### Scenario: Completed setup
- **WHEN** the user completes the required first-run steps
- **THEN** the pipeline can start automatically, the Setup entry is hidden, and the Overview page reports that setup is complete

#### Scenario: Incomplete setup
- **WHEN** a required step is skipped
- **THEN** the pipeline stays idle and the Setup page shows a checklist of what remains

#### Scenario: Region before permission
- **WHEN** the user selects a region during first run before granting capture
- **THEN** the region is saved and the Setup checklist marks that step complete

#### Scenario: Local endpoint without key
- **WHEN** the user selects a credential-free local endpoint during first run
- **THEN** the credential step is marked complete without a key

#### Scenario: Remote endpoint without key
- **WHEN** the user selects a remote endpoint that requires a key and leaves it empty
- **THEN** setup reports the missing credential and translation does not start

#### Scenario: New profile setup
- **WHEN** a new profile is created
- **THEN** the Setup page shows its unconfirmed region and languages while global items remain complete

#### Scenario: Duplicate profile setup
- **WHEN** a complete profile is duplicated
- **THEN** the new profile's Setup page has no remaining items

#### Scenario: Switch to incomplete profile
- **WHEN** the active profile has an incomplete setup
- **THEN** the pipeline stays idle and the Setup page reports the remaining items when settings is opened

### Requirement: Settings navigation
The settings window SHALL provide persistent navigation between Overview, Profiles, Overlay, Translation, Capture, and Advanced sections. Every user-editable persisted setting SHALL remain reachable, and overlay appearance SHALL be a first-class page rather than a collapsed subsection of a technical section.

#### Scenario: Overlay is a first-class page
- **WHEN** the settings window opens
- **THEN** Overlay is visible in the navigation and selecting it shows the overlay appearance and behavior controls without expanding a technical section

#### Scenario: Profiles page
- **WHEN** the settings window opens
- **THEN** Profiles is visible in the navigation and selecting it shows the profile list and management actions

#### Scenario: Active profile visible
- **WHEN** a profile is active
- **THEN** the navigation or page header shows its name

#### Scenario: All settings remain reachable
- **WHEN** the user visits the navigation sections
- **THEN** every user-editable persisted overlay, dialogue, capture, translation, OCR, credential, and profile setting has a control

#### Scenario: Narrow window
- **WHEN** the settings window is narrowed toward its minimum size
- **THEN** navigation remains usable and the content remains reachable without horizontal scrolling

## ADDED Requirements

### Requirement: Profile management UI
The settings window SHALL provide a Profiles section that lists all profiles, marks the active one, and offers create, duplicate, rename, delete, and select actions. It SHALL prevent deleting the `default` profile and SHALL require confirmation before deleting any other profile. It SHALL indicate which settings are per-profile and which are global.

#### Scenario: Create a profile
- **WHEN** the user creates a profile
- **THEN** it appears in the list, starts from the global defaults with an unconfirmed region and languages, and becomes active

#### Scenario: Duplicate a profile
- **WHEN** the user duplicates the active profile
- **THEN** the new profile copies its overrides and confirmations and appears in the list

#### Scenario: Rename a profile
- **WHEN** the user renames a profile
- **THEN** the list and active-profile label update while the profile's values are preserved

#### Scenario: Delete a profile
- **WHEN** the user deletes a non-default profile
- **THEN** it is removed, and if it was active the `default` profile becomes active

#### Scenario: Delete the default profile
- **WHEN** the user attempts to delete the `default` profile
- **THEN** the action is disabled or rejected

#### Scenario: Save before switching
- **WHEN** the user selects another profile while the draft has unsaved valid edits
- **THEN** the draft is saved before the switch; if the draft is invalid the switch is blocked with an explanation

#### Scenario: Per-profile indication
- **WHEN** the user edits a per-profile setting
- **THEN** the UI indicates that the change applies to the active profile

#### Scenario: External switch
- **WHEN** the active profile changes while the settings window is open
- **THEN** the window shows the new active profile and reloads its values, or explains which unsaved edits block the reload
