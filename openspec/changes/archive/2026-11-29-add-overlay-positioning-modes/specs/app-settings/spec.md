# Spec Delta

## MODIFIED Requirements

### Requirement: Tray controls and status
The application SHALL provide a tray entry with pause or resume, select subtitle region, position overlay, a Profiles submenu, open settings, and quit actions, and SHALL expose the current status: capturing, translating, paused, or error, plus the active profile. The status SHALL reflect the actual pipeline state.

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

## ADDED Requirements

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
