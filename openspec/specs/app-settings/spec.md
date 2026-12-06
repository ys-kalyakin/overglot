# app-settings Specification

## Purpose

Persists user configuration and lets the user choose the monitor, subtitle region, languages, context, appearance, and credentials.

## Requirements

### Requirement: Persistent configuration
The system SHALL persist global configuration and named game profiles in user-editable TOML files under the XDG configuration directory and SHALL apply documented defaults for missing values. The active profile SHALL be persisted in the global configuration. Invalid values SHALL be reported and replaced by defaults without preventing startup. Persisted settings SHALL include the dialogue advance mode, history slots, per-slot line capacity, placeholder mode, previous-line dimming, minimum visible time, minimum recognized-text length, custom recognized-text filter patterns, maximum concurrent translation requests, translation endpoint, model, streaming enablement, settle time, and growth settle time.

#### Scenario: Restart
- **WHEN** the application restarts after a successful setup
- **THEN** the active profile, monitor, region, languages, provider settings, overlay appearance, advance mode, dialogue history settings, minimum text length, and custom filter patterns are restored

#### Scenario: Missing minimum text length
- **WHEN** an existing configuration file has no minimum recognized-text length
- **THEN** the system uses the default of 15 characters and reports no error

#### Scenario: Missing custom filter patterns
- **WHEN** an existing profile file has no custom filter pattern list
- **THEN** the system uses an empty list and reports no error

#### Scenario: Malformed configuration
- **WHEN** the configuration file cannot be parsed
- **THEN** the system reports the problem, starts with defaults, and preserves the invalid file for inspection

#### Scenario: Invalid value
- **WHEN** a setting is outside its supported range
- **THEN** the system reports the invalid value and uses the default instead of failing to start

#### Scenario: Invalid custom filter expression
- **WHEN** a profile file contains an expression that does not compile
- **THEN** the system reports the expression, drops it from the effective list, keeps the remaining expressions usable, and continues startup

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

### Requirement: Dialogue panel and pacing settings
The settings UI SHALL expose the number of history slots, per-previous-entry line capacity, placeholder mode (`source`, `dots`, or `none`), previous-line dimming, minimum visible time, minimum recognized-text length, maximum concurrent translation requests, and the global settle and growth times used by typewriter profiles. Values outside supported ranges SHALL be rejected or replaced by defaults, and valid changes SHALL apply without a restart where the pipeline can update live.

#### Scenario: History slots
- **WHEN** the user changes the number of history slots
- **THEN** the panel is laid out again with the new maximum footprint, keeps its region-facing edge, and shows only populated slots

#### Scenario: Line capacity
- **WHEN** the user changes the previous-entry line capacity
- **THEN** previous entries are capped at the new value while the current entry continues to wrap fully within the output-space budget

#### Scenario: Placeholder mode
- **WHEN** the user changes the placeholder mode
- **THEN** pending slots use the new placeholder style

#### Scenario: Minimum text length
- **WHEN** the user changes the minimum recognized-text length
- **THEN** subsequent recognitions use the new threshold without restarting the application

#### Scenario: Concurrency
- **WHEN** the user changes the maximum concurrent translation requests
- **THEN** the new limit applies to subsequent scheduling without restarting the application

#### Scenario: Settle time
- **WHEN** the user changes the global settle time
- **THEN** subsequent lines in typewriter profiles use the new wait, while instant profiles remain unaffected

#### Scenario: Growth settle time
- **WHEN** the user changes the global growth settle time
- **THEN** subsequent growing lines in typewriter profiles use the new wait, while instant profiles remain unaffected

#### Scenario: Instant text preset
- **WHEN** the user selects the `instant` text reveal mode for the active profile
- **THEN** the effective settle and growth waits are both zero and the global timing controls keep their stored values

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

### Requirement: Cutout summary on the Capture page

The Capture page SHALL show how many cutouts are excluded from the saved subtitle region and SHALL explain that Shift+drag adds a cutout in the fullscreen picker. The summary SHALL update after the picker closes. Settings SHALL NOT provide individual cutout editing or removal.

#### Scenario: Saved cutouts are shown

- **WHEN** the saved region has cutouts
- **THEN** the Capture page shows the number of excluded pieces next to the saved region

#### Scenario: No cutouts

- **WHEN** the saved region has no cutouts
- **THEN** the Capture page shows no excluded-piece count

#### Scenario: Picker adds cutouts

- **WHEN** the user confirms a region with cutouts from settings
- **THEN** the Capture page shows the new count without reopening settings

#### Scenario: Picker cancellation keeps the count

- **WHEN** the user cancels the picker
- **THEN** the Capture page keeps the previously saved cutout count

#### Scenario: Picker guidance

- **WHEN** the user reads the Capture page help for the region picker
- **THEN** it explains Shift+drag as the way to exclude a piece from the region

#### Scenario: No individual removal

- **WHEN** the saved region has cutouts
- **THEN** settings offers no control to delete a single cutout; redrawing the base region clears them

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

### Requirement: Credential handling
The system SHALL read the provider credential from the environment or the configuration when the endpoint requires one, and SHALL allow a credential-free endpoint. It SHALL NOT display the credential in full, log it, or include it in diagnostics.

#### Scenario: Environment credential
- **WHEN** the credential is provided through the environment
- **THEN** the system uses it without requiring it in the configuration file

#### Scenario: Diagnostics redaction
- **WHEN** settings or diagnostics are displayed or exported
- **THEN** the credential value is masked or omitted

#### Scenario: Credential-free endpoint
- **WHEN** the configured endpoint does not require a credential
- **THEN** the system starts translation without one and sends no authorization header

#### Scenario: Missing remote credential
- **WHEN** the configured remote endpoint requires a credential and none is configured
- **THEN** translation is disabled with an actionable error while capture and OCR continue

#### Scenario: Legacy environment credential
- **WHEN** only the legacy DeepSeek environment variable is set
- **THEN** it is used as a fallback for the generic provider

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
- **WHEN** the user selects `below`, `above`, `overlay`, or `manual` placement
- **THEN** the preview places the panel according to that mode, including an overlapping position for `overlay` and the saved coordinates for `manual`

#### Scenario: Manual position changes
- **WHEN** the active profile's manual position changes after a positioning session
- **THEN** the preview redraws the panel at the new coordinates without reopening the window

#### Scenario: Preview without capture
- **WHEN** no capture permission, region, or running pipeline is available
- **THEN** the preview still renders with the mock scene

#### Scenario: Preview state controls
- **WHEN** the user toggles the preview's history or pending controls
- **THEN** the preview shows the corresponding dialogue state

#### Scenario: Current entry grows
- **WHEN** the preview's current sample needs more lines than `slot_lines`
- **THEN** the preview wraps it fully and grows the mock panel, while previous samples remain capped and ellipsized

### Requirement: Readable preview when pending content is hidden

When the preview content would render no visible text because its only entry is a pending placeholder and the pending placeholder mode is `none`, the preview SHALL show a current translation sample instead of an empty panel. The fallback SHALL keep the preview usable for inspecting text, color, size, and layout while pending content is hidden.

#### Scenario: Empty pending preview falls back to a current sample
- **WHEN** the overlay has zero history slots, the preview Pending control is enabled, and the pending placeholder mode is `none`
- **THEN** the preview displays the current translation sample instead of an empty panel

#### Scenario: Fallback reflects text settings
- **WHEN** the fallback sample is visible and the user changes font size, font family, or text color
- **THEN** the preview updates immediately with the new appearance

#### Scenario: Visible pending sample is preserved
- **WHEN** the pending placeholder mode is `source` or `dots`
- **THEN** the preview shows the pending sample as before

### Requirement: Overlay presets and section reset
The Overlay page SHALL offer the presets `Default`, `Cinema`, `Compact`, and `High contrast`, each setting a coherent group of overlay appearance values within supported ranges. It SHALL offer a reset for each overlay control group and for the whole Overlay section. Presets and resets SHALL NOT change capture, translation, OCR, or credential settings.

#### Scenario: Apply a preset
- **WHEN** the user selects a preset
- **THEN** the overlay appearance controls and the preview update immediately, and the values persist through the normal save flow

#### Scenario: Presets preserve positioning
- **WHEN** the user applies a preset while a profile has `overlay`, `manual`, or a custom gap selected
- **THEN** the placement mode, gap, and manual coordinates are unchanged

#### Scenario: Manual edit after a preset
- **WHEN** the user changes a preset-controlled overlay value after selecting a preset
- **THEN** the preset indicator changes to `Custom`

#### Scenario: Section reset
- **WHEN** the user resets an overlay control group or the whole Overlay section
- **THEN** the affected values return to their defaults and the preview updates

#### Scenario: Position group reset
- **WHEN** the user resets the Position group or the whole Overlay section
- **THEN** the placement returns to `below`, the gap returns to its default, and any saved manual position is cleared

#### Scenario: Unrelated settings are unchanged
- **WHEN** the user applies a preset or reset
- **THEN** capture, translation, OCR, and credential settings remain unchanged

### Requirement: Overlay control presentation
The Overlay page SHALL present appearance controls in intent-based groups with user-facing labels and short help text. Placement mode, gap, manual coordinates, the place-on-screen action, text size and color, panel width, padding and corners, history, dimming, and pending-placeholder controls SHALL be directly visible. Pipeline timing, concurrency, backend selection, and diagnostics SHALL be under Advanced.

#### Scenario: Appearance groups are visible
- **WHEN** the Overlay page is open
- **THEN** position, text, panel, history, pending, and behavior controls are present

#### Scenario: User-facing labels and help
- **WHEN** the user reads the overlay controls
- **THEN** labels describe the visible effect, and placement, history, dimming, and pending-placeholder controls include short explanatory help

#### Scenario: Technical settings stay in Advanced
- **WHEN** the user opens Advanced
- **THEN** pipeline timing, concurrency, backend, and diagnostic controls are available there and are not mixed into the Overlay page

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

### Requirement: Readable settings typography
The settings window SHALL render body and button text at no less than 15 logical pixels, helper and caption text at no less than 13 logical pixels, and numeric readouts at no less than 14 logical pixels at the default UI scale. Text SHALL NOT be clipped by its control at those sizes.

#### Scenario: Body and helper text sizes
- **WHEN** the settings window opens at the default UI scale
- **THEN** body and button labels are at least 15 logical pixels tall, helper text is at least 13 logical pixels, and numeric readouts are at least 14 logical pixels

#### Scenario: No clipped labels
- **WHEN** a page shows labels, help text, or numeric values at the increased sizes
- **THEN** each label is fully visible inside its row without vertical or horizontal clipping

### Requirement: Comfortable control sizing
The settings window SHALL provide an interaction height of at least 32 logical pixels for buttons, text fields, combo boxes, and sliders, and SHALL use spacing and card padding that keep adjacent controls visually separated at the increased text sizes.

#### Scenario: Widgets are easy to target
- **WHEN** the user interacts with a settings page
- **THEN** buttons, text fields, combo boxes, and slider tracks expose at least 32 logical pixels of vertical interaction area

#### Scenario: Controls do not crowd each other
- **WHEN** a card contains multiple rows of controls
- **THEN** consecutive rows and widgets remain visually separated and no label touches the next control

### Requirement: Larger default window
The settings window SHALL open with an inner size of at least 1200 by 840 logical pixels and SHALL remain usable when resized down to its minimum size without horizontal scrolling.

#### Scenario: Default opening size
- **WHEN** the user opens the settings window
- **THEN** the initial inner size is at least 1200 by 840 logical pixels

#### Scenario: Minimum size
- **WHEN** the user narrows the settings window to its minimum size
- **THEN** navigation stays usable, content remains reachable with vertical scrolling, and no horizontal scrollbar appears

### Requirement: Overlay font family control

The Overlay page SHALL provide a font family picker with a System default option and the installed font families. It SHALL show a saved family even when that family is not installed, SHALL update the live preview immediately on selection, and SHALL persist valid selections through the normal auto-save flow.

#### Scenario: Picker contents

- **WHEN** the user opens the font family picker
- **THEN** it offers a System default option and the installed font families, with the current selection indicated

#### Scenario: System default selected

- **WHEN** the user selects the System default option
- **THEN** the overlay setting no longer names a specific family and preview and live overlay use the system sans-serif default

#### Scenario: Installed family selected

- **WHEN** the user selects an installed font family
- **THEN** the preview updates immediately, the selection is auto-saved, and the live overlay uses it without a restart

#### Scenario: Saved family is not installed

- **WHEN** the configuration names a family that is not installed on this system
- **THEN** the picker still shows that name, explains that a fallback font is in use, and allows selecting another family or the System default

### Requirement: Settings window close and reopen

The settings window opened from the running application SHALL run as a separate process, so closing it SHALL NOT stop capture, translation, the overlay, or the tray. A later open request SHALL open a fresh settings window without restarting the application. Saved settings SHALL apply to the running application through its control channel. The standalone settings command SHALL exit when its window closes.

#### Scenario: Close runtime settings

- **WHEN** the user closes a settings window opened from the tray
- **THEN** only that window and its process end, while capture, translation, the overlay, and the tray continue

#### Scenario: Reopen runtime settings

- **WHEN** the user opens settings again from the tray after closing it
- **THEN** a new settings window opens with the current configuration and the application does not restart

#### Scenario: Apply a saved change

- **WHEN** the user changes the overlay font in a settings window opened from the tray
- **THEN** the running overlay receives the saved change without restarting

#### Scenario: Standalone command

- **WHEN** `overglot settings` was started directly with no running application and its window closes
- **THEN** the command exits

### Requirement: Font family preset and reset behavior

Overlay presets SHALL preserve the selected font family. The Text group reset and the full Overlay reset SHALL restore the system default family, and the preview SHALL reflect the result immediately.

#### Scenario: Preset keeps the font

- **WHEN** the user applies an overlay preset while a custom font family is selected
- **THEN** the preset values apply and the font family remains selected

#### Scenario: Text group reset

- **WHEN** the user resets the Text group
- **THEN** the font family returns to the system default along with the text size and color defaults

#### Scenario: Full overlay reset

- **WHEN** the user resets the whole Overlay section
- **THEN** the font family returns to the system default and the preview shows the default text rendering

### Requirement: Translation provider settings
The settings UI SHALL expose translation engine selection with a settings panel per engine type. The `openai` engine keeps its base URL, model, optional API key, streaming toggle, and provider presets, and every other engine exposes its own fields. The UI SHALL validate per-engine fields, apply valid changes without restarting the application, and changing the active engine SHALL NOT clear the translation cache.

#### Scenario: DeepSeek preset
- **WHEN** the user selects the DeepSeek preset
- **THEN** the base URL and model fields are filled with the DeepSeek defaults and any required provider options are enabled

#### Scenario: Custom endpoint
- **WHEN** the user enters a different base URL and model
- **THEN** the fields are validated and subsequent translation requests use them

#### Scenario: Streaming toggle
- **WHEN** the user enables or disables streaming
- **THEN** subsequent requests use the selected mode without restarting the application

#### Scenario: Invalid endpoint
- **WHEN** the base URL or model is empty or malformed
- **THEN** the setting shows an inline error and the previously persisted value remains in effect

#### Scenario: Optional key
- **WHEN** the user leaves the API key empty for a credential-free endpoint
- **THEN** the setting saves and translation can start without an authorization header

#### Scenario: Endpoint change invalidates cache
- **WHEN** the user changes the endpoint or model of the active engine
- **THEN** the cache identity changes, previous entries are not reused under the new identity, and the cache store is not cleared

#### Scenario: Engine type selection
- **WHEN** the user selects a different engine type on the Translation page
- **THEN** that engine's settings panel is shown, the choice is saved, and subsequent translation uses the selected engine without restarting the application

#### Scenario: Per-engine panels
- **WHEN** the user selects the `ollama` or `deepl` engine
- **THEN** the page shows that engine's own fields — server address and model, or authentication key — and hides the `openai` fields

#### Scenario: Engine switch keeps the cache
- **WHEN** the user switches the active engine type
- **THEN** both cache tiers remain populated and entries of the previous engine stay reachable when switching back

### Requirement: Translation engine fallback ordering
The Translation settings page SHALL let the user enable engines and order them into the fallback chain, showing which engine is primary. The default configuration SHALL contain only the primary engine. A changed chain SHALL apply to subsequent translation without restarting the application.

#### Scenario: Chain order configured
- **WHEN** the user enables several engines and orders them
- **THEN** the first is the primary engine and failures fall through in the displayed order

#### Scenario: Default single engine
- **WHEN** no chain was configured
- **THEN** only the primary engine is enabled and translation behavior is unchanged

#### Scenario: Chain applies live
- **WHEN** the user reorders or disables engines while translation runs
- **THEN** subsequent lines use the new chain without restarting the application

### Requirement: Bergamot model management
The settings UI SHALL provide Bergamot model-package management for the configured language pair: downloading, repairing, and removing packages, mirroring the existing OCR model management. While a required package is missing, the Bergamot engine SHALL be shown as unavailable with an actionable explanation.

#### Scenario: Download package
- **WHEN** the user downloads the model package for the configured language pair
- **THEN** the Bergamot engine becomes usable and the UI shows it as available

#### Scenario: Repair and remove
- **WHEN** the user repairs or removes a model package
- **THEN** the action completes without restarting the application and the availability state updates

#### Scenario: Missing package is visible
- **WHEN** a required model package is absent
- **THEN** the UI marks Bergamot unavailable and explains how to install it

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

### Requirement: Per-profile subtitle text reveal setting
The settings UI SHALL expose a per-profile subtitle text reveal mode with `typewriter` (default) and `instant` values, persist it in the active game profile, and apply it to the running pipeline without restarting. The UI SHALL explain that `instant` disables the settle and growth waits for that profile and that `typewriter` uses the global timing values. The system SHALL NOT infer the mode from observed timing.

#### Scenario: Select instant
- **WHEN** the user selects `instant` for the active profile
- **THEN** the mode is saved in that profile, subsequent complete lines are confirmed on the next pipeline tick, and growing lines receive no growth wait

#### Scenario: Select typewriter
- **WHEN** the user selects `typewriter` for the active profile
- **THEN** the mode is saved and subsequent lines use the global settle and growth times

#### Scenario: Unset mode
- **WHEN** the active profile has no text reveal mode
- **THEN** the UI shows `typewriter`, the pipeline uses the global waits, and no error is reported

#### Scenario: Apply while running
- **WHEN** the user changes the mode while capture is running
- **THEN** subsequent lines use the new effective waits without restarting the application

#### Scenario: Profile switch
- **WHEN** the active profile changes
- **THEN** the new profile's text reveal mode applies to subsequent lines without restarting the application

#### Scenario: Restart restores the mode
- **WHEN** the application restarts after the mode was saved in the active profile
- **THEN** the control and the effective waits use that saved mode

#### Scenario: No automatic switching
- **WHEN** the observed subtitle timing would suggest a different mode
- **THEN** the system keeps the configured mode

#### Scenario: Help explains the tradeoff
- **WHEN** the mode control is displayed
- **THEN** the UI explains that `instant` skips stabilization and can translate a partial line if OCR first sees a fragment, while `typewriter` waits for the global settle times

### Requirement: OCR detector input limit setting
The settings UI SHALL expose a global OCR detector input limit on the Advanced page, defaulting to 960 pixels and accepting 480 to 1280 pixels. It SHALL explain that a lower value reduces CPU and may reduce recognition of small text, persist the value with the debounced save flow, and apply it without restarting. An out-of-range value SHALL show an inline error and keep the previous value.

#### Scenario: Default limit
- **WHEN** no detector limit has been configured
- **THEN** the control shows 960 pixels and OCR uses that value

#### Scenario: Lower value applies live
- **WHEN** the user saves a lower valid limit while capture is running
- **THEN** subsequent OCR runs use the new detector limit without restarting the application

#### Scenario: Out-of-range value
- **WHEN** the user enters a value below 480 or above 1280
- **THEN** an inline error appears and the previously persisted value remains in effect

#### Scenario: Restart restores the limit
- **WHEN** the application restarts after the limit was saved
- **THEN** the control and the OCR engine use the saved value

#### Scenario: Help explains the tradeoff
- **WHEN** the detector limit control is displayed
- **THEN** the UI explains that a lower limit reduces CPU and may lose small text

### Requirement: Idle settings window repaint
The settings window SHALL NOT request continuous repaints while it is open, idle, and no operation is pending. It SHALL paint on user input and when runtime status or a pending operation changes. While an asynchronous operation is pending, it MAY refresh at that operation's required cadence.

#### Scenario: Idle window
- **WHEN** the settings window has received no input and no operation is pending for 10 seconds
- **THEN** it stops requesting periodic repaints and uses at most 1% of one core

#### Scenario: Runtime status changes
- **WHEN** the runtime reports a new capture or pipeline status while the window is idle
- **THEN** the window updates without requiring continuous polling

#### Scenario: Pending operation
- **WHEN** a capture request, model download, or other asynchronous operation is pending
- **THEN** the window refreshes until the operation reaches a terminal state

#### Scenario: User input
- **WHEN** the user moves the pointer, clicks, or types
- **THEN** the window repaints immediately

### Requirement: Per-profile static-content idle mode setting
The settings UI SHALL expose a per-profile adaptive OCR (static-content idle) toggle in the Profiles section, persist it in the active game profile, and apply it without restarting. It SHALL default to on when the profile does not set it. The UI SHALL explain that enabling it stops OCR while recognized text and its band stay stable, keeps the last overlay visible, and keeps capture at the configured rate. Turning it off runs OCR at the fixed capture cadence and SHALL be labelled the high-CPU choice.

#### Scenario: Toggle on
- **WHEN** the user enables adaptive OCR for the active profile
- **THEN** it is saved to that profile and the pipeline uses adaptive scheduling without restarting the application

#### Scenario: Toggle off
- **WHEN** the user disables adaptive OCR for the active profile
- **THEN** OCR runs at the fixed capture cadence and the UI labels the choice as high CPU

#### Scenario: Unset mode
- **WHEN** the active profile has no adaptive OCR value
- **THEN** the toggle shows on, the pipeline uses adaptive scheduling, and no error is reported

#### Scenario: Profile switch
- **WHEN** the active profile changes
- **THEN** the new profile's adaptive OCR value applies without restarting the application

#### Scenario: Restart restores the toggle
- **WHEN** the application restarts after the toggle was saved in the active profile
- **THEN** the control and the running pipeline use that saved value

#### Scenario: Per-profile indication
- **WHEN** the user edits the toggle
- **THEN** the UI indicates that the change applies to the active profile

#### Scenario: New line while idle
- **WHEN** adaptive OCR is on and a new subtitle line appears while the pipeline is locked
- **THEN** capture continues at the configured rate and the new line is recognized without waiting for the deep-idle probe

### Requirement: Per-profile OCR filter pattern editor
The settings UI SHALL expose a multiline custom-filter editor on the Advanced page with one regular expression per line. The editor SHALL be labeled as part of the active game profile and SHALL explain that matching fragments are removed before translation. It SHALL support up to 64 non-empty expressions of up to 512 characters each, SHALL show compile errors next to the editor, and SHALL NOT save an invalid list. A valid change SHALL apply to the running pipeline without restarting.

#### Scenario: Editor location and format
- **WHEN** the user opens the Advanced settings page
- **THEN** a custom-filter editor is visible with one expression per line and a note that the setting belongs to the active profile

#### Scenario: Empty list
- **WHEN** the editor contains only blank lines
- **THEN** the saved list is empty and no custom filtering is applied

#### Scenario: Valid patterns are saved and applied
- **WHEN** the user enters one valid expression per line that matches a vehicle plate and pauses
- **THEN** the expressions are saved in the active profile and subsequent recognitions remove matching fragments without restarting

#### Scenario: Invalid expression is rejected
- **WHEN** the editor contains an expression that does not compile
- **THEN** an inline error shows the compile failure, the window does not report `Saved`, and the previously persisted list remains in effect

#### Scenario: Pattern limits
- **WHEN** the editor contains more than 64 expressions or an expression longer than 512 characters
- **THEN** an inline error explains the limit and the list is not saved

#### Scenario: Syntax help and example
- **WHEN** the user reads the editor help text
- **THEN** it states that expressions use Rust regular-expression syntax, are case-sensitive unless `(?i)` is used, and includes a vehicle-plate example

#### Scenario: Profile switch refreshes the editor
- **WHEN** the active profile changes while the settings window is open
- **THEN** the editor shows the newly active profile's expression list

### Requirement: Static-content idle tuning settings
The settings UI SHALL expose global adaptive OCR tuning in Advanced: subtitle-band enter and unlock thresholds, text similarity, consecutive similar passes, the minimum time before a locked band can release, and stable-text and deep-idle OCR probe intervals with the burst length. Each value SHALL have a documented default and range, persist with the debounced save flow, and apply without restart. Capture frame rate SHALL remain independent of these intervals.

#### Scenario: Tuning applies live
- **WHEN** the user changes an adaptive OCR tuning value while capture is running
- **THEN** subsequent OCR probe decisions use the new value without restarting the application

#### Scenario: Capture rate is unaffected
- **WHEN** the user changes the stable-text or deep-idle probe interval
- **THEN** capture continues at the configured frame rate and only OCR dispatch timing changes

#### Scenario: Out-of-range value
- **WHEN** a tuning value is outside its supported range
- **THEN** an inline error appears next to that setting and the previously persisted value remains in effect

#### Scenario: Defaults
- **WHEN** no tuning value has been configured
- **THEN** the documented defaults are used and no error is reported

#### Scenario: Restart restores tuning
- **WHEN** the application restarts after tuning values were saved
- **THEN** the controls and the pipeline use the saved values

#### Scenario: Help explains the tradeoff
- **WHEN** the tuning controls are displayed
- **THEN** the UI explains that a higher unlock threshold and a longer minimum idle time make the lock harder to leave and delay a new line, while the probe intervals control how often OCR checks stable or absent text and do not slow capture

### Requirement: Capture permission state for the selected monitor
The Capture page SHALL show whether capture permission applies to the selected game monitor, whether a new grant is needed after a monitor change or a lost/stale capture session, and whether a request is pending. It SHALL consume the request outcome, refresh the runtime-owned state without requiring user input, and SHALL NOT claim to wait for a system dialog when the request did not start one. A single action press after a failure SHALL either open the system dialog or report why it could not.

#### Scenario: Monitor change is saved
- **WHEN** the user selects a different explicit game monitor
- **THEN** the setting is saved, the permission chip changes to a needs-renewal state immediately, and the page explains that capture must be granted again for the new monitor

#### Scenario: Capture request is delivered
- **WHEN** the user presses **Запросить захват** and the running instance accepts the request
- **THEN** the page reports the runtime outcome: a fresh request is starting, the healthy configured monitor is already active, or a specific error prevented the start

#### Scenario: Monitor changes while a start is pending
- **WHEN** the user changes the monitor while the page is waiting for an earlier start or dialog
- **THEN** the page leaves the waiting state, shows the needs-renewal state, and the next press replaces the superseded attempt with a fresh dialog for the new monitor

#### Scenario: Request after a lost or stale session
- **WHEN** the runtime has cleared the grant because a start stalled, a session went silent, or permission was lost
- **THEN** the page shows the needs-renewal state and one press asks the runtime for a fresh capture request without requiring an application restart

#### Scenario: Pending request refreshes itself
- **WHEN** a capture request is pending and the user does not move the pointer or click
- **THEN** the page refreshes its status and permission state on its own until the runtime reports success, an error, or a timeout

#### Scenario: Runtime is unreachable
- **WHEN** the settings window cannot deliver the capture request to the running instance
- **THEN** the page shows a connection error and does not claim that a system dialog is pending

#### Scenario: Grant is refreshed externally
- **WHEN** the runtime stores or clears the capture grant while the settings window is open
- **THEN** the permission state on the page is refreshed without requiring the window to be reopened

#### Scenario: Same monitor already capturing
- **WHEN** the user requests capture for a monitor that a healthy session is already capturing
- **THEN** the page reports that capture is already active on that monitor instead of waiting for a new dialog

#### Scenario: No restart is required
- **WHEN** the user requests capture after a monitor change or after the runtime clears a stale grant
- **THEN** the system dialog opens or the page shows an actionable error without restarting the application or reopening the settings window

### Requirement: Capture permission setup follows the selected monitor
The setup checklist SHALL mark capture permission incomplete when a monitor change clears the grant, and SHALL mark it complete again after a successful grant for the selected monitor. It SHALL NOT treat a grant for a different monitor as satisfying the selected monitor.

#### Scenario: Monitor change reopens the setup item
- **WHEN** the user selects a different game monitor and the previous grant is cleared
- **THEN** the setup checklist shows capture permission as incomplete until a new grant succeeds

#### Scenario: Successful regrant completes the item
- **WHEN** the user grants capture for the selected monitor after a monitor change
- **THEN** the setup checklist marks capture permission complete and the pipeline can start

### Requirement: Bergamot package plan in settings

The Translation page's Bergamot panel SHALL show the package plan for the selected language pair: a single direct package, or the pair of packages used for pivot translation. Download, repair, and remove SHALL apply to every package the plan needs, and the pair's availability SHALL reflect all required packages.

#### Scenario: Download a pivot pair
- **WHEN** the selected pair needs pivot translation and neither package is installed
- **THEN** the download action installs both packages, showing progress, and the pair becomes available when both are ready

#### Scenario: Missing leg is visible
- **WHEN** one pivot package is ready and the other is missing or corrupt
- **THEN** the panel marks the pair unavailable and names the package that still needs installation or repair

#### Scenario: Remove disables the pair
- **WHEN** the user removes a package the plan needs
- **THEN** the pair becomes unavailable without restarting and the panel explains what is missing

#### Scenario: Pair outside the catalog
- **WHEN** no package or pivot plan exists for the selected pair
- **THEN** the download action is unavailable and the panel explains that the pair is not published

### Requirement: Bergamot engine download in settings

The Bergamot panel SHALL show whether the prebuilt `translateLocally` engine is available and SHALL offer **Скачать движок** when the catalog has an artifact for the platform. The engine binary SHALL NOT be part of the distribution. When no artifact is catalogued or the download fails, the panel SHALL explain the manual route through `OVERGLOT_BERGAMOT_ENGINE`.

#### Scenario: Download the engine from settings
- **WHEN** the engine is missing and a release artifact is catalogued
- **THEN** the panel offers the download, shows progress, verifies the archive and extracted binary, and reports success after the install

#### Scenario: Checksum mismatch
- **WHEN** the downloaded archive or extracted binary does not match the catalog
- **THEN** the panel reports an actionable error, installs nothing, and keeps the download action available for a retry

#### Scenario: Manual installation is explained
- **WHEN** the engine is missing and no artifact is catalogued
- **THEN** the panel explains where to place the binary or which environment variable to set, and does not offer a dead download action

#### Scenario: Engine already installed
- **WHEN** the engine is available at a resolved location
- **THEN** the panel reports it as installed, shows the path, and does not offer the download

#### Scenario: No bundled engine
- **WHEN** the application is installed from its distribution package
- **THEN** the engine binary is absent and the panel requires the download or a user-supplied path before Bergamot can translate

### Requirement: Scrollbar-free settings content
The settings window SHALL NOT draw persistent vertical scrollbar tracks in page content or the Overlay inspector and SHALL NOT reserve layout width for them. Every page SHALL remain scrollable with the mouse wheel, trackpad, and Page Up/Page Down keys, and right-aligned values SHALL remain fully visible at every supported window size.

#### Scenario: No visible scrollbar
- **WHEN** a settings page is taller than the viewport
- **THEN** the page scrolls without drawing a scrollbar track or reserving a bar column

#### Scenario: Right-aligned value visible
- **WHEN** a page shows a right-aligned numeric readout and its content overflows
- **THEN** the full value stays inside the content area

#### Scenario: Keyboard scrolling
- **WHEN** the pointer is over the settings window and the user presses Page Down or Page Up
- **THEN** the active page scrolls by one viewport in that direction

### Requirement: Font-safe settings marks
The settings window SHALL render active-state, reorder, separator, and dimension marks with painted shapes or Cyrillic/ASCII text instead of glyphs missing from the bundled UI font. No settings control SHALL show a missing-glyph box.

#### Scenario: Active profile marker
- **WHEN** the Profiles page lists active and inactive profiles
- **THEN** each row shows a painted filled or hollow dot with no text-glyph placeholder

#### Scenario: Engine order actions
- **WHEN** the Translation page shows the engine chain
- **THEN** reorder actions use readable text labels instead of arrow glyphs

#### Scenario: Value separators
- **WHEN** the Overview or Bergamot panel shows a language pair, region size, or package status
- **THEN** separators use Cyrillic or ASCII text that the bundled font renders

### Requirement: Labeled overlay history controls
The Overlay page SHALL label the two numeric history controls as **Предыдущих реплик** and **Строк в реплике** and SHALL explain that they set how many previous entries remain visible and how many wrapped lines each previous entry can occupy; the current entry wraps fully and may grow the panel.

#### Scenario: History controls are labeled
- **WHEN** the user opens the Overlay page's History card
- **THEN** both numeric groups have visible labels and the ranges 0–4 and 1–4 are clear

#### Scenario: Preview reflects changes
- **WHEN** the user changes either numeric control
- **THEN** the preview updates and the help text describes the effect on panel height, including that `Строк в реплике` caps previous entries rather than the current one

#### Scenario: Current line help
- **WHEN** the user reads the help for `Строк в реплике`
- **THEN** it explains that the current entry is not capped and grows within the output-space budget

### Requirement: Target language picker
The Translation page SHALL present the target language as a labeled picker with common languages (Russian, English, Japanese, German, French, Spanish, Chinese, Korean, Ukrainian). It SHALL show a saved custom code as the current value and SHALL keep custom code entry reachable. Selecting a language SHALL save it to the active profile and apply it to subsequent translations without clearing the cache.

#### Scenario: Choose a common language
- **WHEN** the user opens the target-language picker and selects English
- **THEN** the profile saves `en`, the picker shows English, and later translations use English

#### Scenario: Existing custom code
- **WHEN** the active profile already stores a code outside the common list
- **THEN** the picker shows that code as the current value instead of falling back to Russian or an empty value

#### Scenario: Custom code
- **WHEN** the user chooses "Другой код…" and enters a non-empty code
- **THEN** the custom code is saved and used for subsequent translations

#### Scenario: Empty custom code
- **WHEN** the user clears the custom code
- **THEN** validation reports the empty target language next to the control and the previously saved value remains in effect

### Requirement: Overlay positioning controls
The Overlay page SHALL expose `below`, `above`, `overlay`, and `manual` placement, a gap control for `below` and `above`, the active profile's manual coordinates, and a place-on-screen action. It SHALL indicate that positioning is stored per profile, auto-save valid changes, and apply them without restarting the application.

#### Scenario: Modes are available
- **WHEN** the user opens the Position group
- **THEN** all four placement modes are presented and the current mode is marked

#### Scenario: Manual without a saved position
- **WHEN** the active profile has no manual position
- **THEN** the manual option is disabled or prompts the user to place the panel, and selecting it does not create an invalid profile

#### Scenario: Gap applies to adjacent modes
- **WHEN** the selected mode is `below` or `above`
- **THEN** the gap control is available and changes the distance from the OCR region

#### Scenario: Gap is not applied to overlapping modes
- **WHEN** the selected mode is `overlay` or `manual`
- **THEN** the gap control is disabled or hidden and the saved gap value is preserved for a later adjacent mode

#### Scenario: Manual coordinates are shown
- **WHEN** the selected mode is `manual`
- **THEN** the page shows the saved top-left coordinates and offers the place-on-screen action

#### Scenario: Mode change is saved
- **WHEN** the user selects a different placement mode
- **THEN** it is auto-saved to the active profile, the preview updates, and the live overlay moves without a restart

#### Scenario: Per-profile indication
- **WHEN** the user edits any positioning control
- **THEN** the UI indicates that the change applies to the active profile

#### Scenario: Profile switch
- **WHEN** the active profile changes while the Overlay page is open
- **THEN** the placement mode, gap, and manual coordinates reload from the new profile

#### Scenario: Overlay help explains capture safety
- **WHEN** the user selects `overlay` or a manual position that can cover the subtitle region
- **THEN** the page explains that the panel may cover the subtitles and that capture exclusion is required

### Requirement: On-screen overlay positioning
The settings window SHALL start the positioning session on the game output, show its status, and refresh the saved position after confirmation. It SHALL use the running instance's control channel when available and start a standalone session otherwise, and SHALL NOT claim success when the output or layer-shell is unavailable.

#### Scenario: Start from settings with a running instance
- **WHEN** the user presses the place-on-screen action while the runtime is running
- **THEN** the runtime opens the positioning session and the page shows that positioning is in progress

#### Scenario: Standalone settings
- **WHEN** the user presses the place-on-screen action in a settings window with no running instance
- **THEN** the settings process opens the positioning session directly and saves the confirmed position to the active profile

#### Scenario: Confirmed position is refreshed
- **WHEN** the positioning session confirms a new position
- **THEN** the page shows the saved coordinates and the preview updates without reopening the window

#### Scenario: Cancelled position
- **WHEN** the positioning session is cancelled
- **THEN** the page reports the cancellation and keeps the previous position and mode

#### Scenario: Session already open
- **WHEN** a positioning session is already open and the user requests another one
- **THEN** no second session is opened and the page reports that positioning is already active

#### Scenario: Positioning is unavailable
- **WHEN** layer-shell, the game output, or capture exclusion is unavailable
- **THEN** the page shows an actionable error and the saved position is unchanged

#### Scenario: No false success
- **WHEN** the runtime cannot deliver the positioning request
- **THEN** the page reports the connection error and does not claim that a session is open

### Requirement: Overlay position source and reset
The Overlay page SHALL show whether the effective placement and gap come from the active profile or from global defaults. When the active profile overrides them, the page SHALL offer an explicit action that clears the profile's stored position, including manual coordinates, so the global defaults apply without restarting the application.

#### Scenario: Profile override is identified
- **WHEN** the active profile stores an overlay position that differs from the global defaults
- **THEN** the Position group labels the effective position as a profile override and shows its mode, gap, and manual coordinates when present

#### Scenario: Global defaults are identified
- **WHEN** the active profile has no stored overlay position
- **THEN** the Position group labels the effective position as coming from the global defaults

#### Scenario: Clear the profile override
- **WHEN** the user confirms the clear-override action
- **THEN** the profile's stored placement, gap, and manual coordinates are removed, the page shows the global defaults, and the live overlay moves to the global position without a restart

#### Scenario: Manual becomes unavailable after clearing
- **WHEN** the user clears a manual profile override
- **THEN** the manual mode requires placing the panel again and the page does not present stale coordinates as a usable position

#### Scenario: A later mode change creates a new override
- **WHEN** the user selects a placement mode after clearing the override
- **THEN** the choice is saved to the active profile as a new override and applies to the live overlay

#### Scenario: Preview follows the effective source
- **WHEN** the effective position source changes between the profile and global defaults
- **THEN** the Overlay preview and the displayed coordinates reflect the same effective position as the live overlay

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

### Requirement: Overlay text alignment control

The Overlay page SHALL provide a **Text alignment** control with Left, Center, and Right options in the Text group, visible in both panel and in-place modes. The control SHALL update the live preview immediately, persist through the normal auto-save flow, and apply to the running overlay without a restart. Presets SHALL preserve the selected alignment; the Text group reset and the full Overlay reset SHALL restore Left.

#### Scenario: Control visible in both modes

- **WHEN** the Overlay page is open in panel or in-place mode
- **THEN** the Text group shows the Text alignment control with the current value selected

#### Scenario: Preview updates immediately

- **WHEN** the user selects Left, Center, or Right
- **THEN** the preview redraws panel lines or in-place card text with that alignment before the settings are saved

#### Scenario: Live overlay applies the change

- **WHEN** the user changes the alignment while the pipeline is running
- **THEN** the visible overlay uses the new alignment without a restart

#### Scenario: Selection is saved

- **WHEN** the user changes the alignment and pauses
- **THEN** the configuration file contains the new `overlay.text_align` value through the normal auto-save flow

#### Scenario: Preset preserves alignment

- **WHEN** the user applies an overlay preset while a non-default alignment is selected
- **THEN** the preset appearance values apply and the alignment remains selected

#### Scenario: Text group reset

- **WHEN** the user resets the Text group
- **THEN** the alignment returns to Left along with the text size, color, and font family defaults

#### Scenario: Full overlay reset

- **WHEN** the user resets the whole Overlay section
- **THEN** the alignment returns to Left and the preview shows left-aligned text

### Requirement: GigaChat provider settings

The Translation settings page SHALL offer GigaChat as a separate engine with its own settings panel. The panel SHALL show the canonical GigaChat base URL as read-only, a dedicated GigaChat authorization-key field, and a required model selector. Enabling or selecting GigaChat SHALL NOT overwrite the settings of any other engine, and GigaChat SHALL be addable to the fallback chain alongside the OpenAI-compatible engine.

#### Scenario: Select GigaChat

- **WHEN** the user selects GigaChat in the engine list
- **THEN** the panel shows the GigaChat endpoint, authorization-key field, and model selector

#### Scenario: Preserve other engines' settings

- **WHEN** the user switches from GigaChat to another engine and back
- **THEN** the other engine's settings remain unchanged, as do the GigaChat key and model

#### Scenario: GigaChat and OpenAI coexist

- **WHEN** both GigaChat and the OpenAI-compatible engine are enabled
- **THEN** the fallback ordering can contain both and each panel keeps its own settings

#### Scenario: Missing authorization key

- **WHEN** GigaChat is active and no authorization key is configured
- **THEN** the panel shows an actionable credential error and GigaChat translation remains disabled while capture and OCR continue

### Requirement: GigaChat model selector

The GigaChat model selector SHALL offer the known GigaChat chat models and allow a custom model value. The model SHALL be required, SHALL default to `GigaChat-2-Max` when GigaChat is first enabled, and a valid change SHALL apply without restarting the application.

#### Scenario: Known model selected

- **WHEN** the user selects a model from the GigaChat list
- **THEN** the selection is saved and subsequent requests use that model

#### Scenario: Custom model entered

- **WHEN** the user enters a non-empty custom model value
- **THEN** the value is saved and used for subsequent requests

#### Scenario: Empty model rejected

- **WHEN** the user clears the GigaChat model
- **THEN** the panel shows an inline error and the previously persisted model remains in effect

#### Scenario: Default model

- **WHEN** GigaChat is enabled and has no saved model
- **THEN** the selector uses `GigaChat-2-Max`

### Requirement: GigaChat credential masking

The GigaChat authorization key SHALL be treated as a secret: the UI SHALL show only a masked value or its source, and diagnostics and logs SHALL NOT contain the key or an access token. The key MAY be supplied through a GigaChat-specific environment variable or the configuration.

#### Scenario: Stored key is masked

- **WHEN** a GigaChat authorization key is stored or loaded from the environment
- **THEN** the UI shows a masked value or source, never the full key

#### Scenario: Diagnostics redact secrets

- **WHEN** settings or diagnostics are exported
- **THEN** the GigaChat authorization key and OAuth access token are absent

### Requirement: GigaChat model change invalidates cache

Changing the active GigaChat model SHALL change the translation cache identity. Previous entries SHALL remain in the cache store, and switching back to the earlier model SHALL make its entries reachable again.

#### Scenario: Model change

- **WHEN** the user changes the GigaChat model while translation is running
- **THEN** subsequent lookups use the new identity and no cache entry is cleared

#### Scenario: Switch back

- **WHEN** the user switches back to a previously used GigaChat model
- **THEN** entries cached under that model identity are reachable again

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
