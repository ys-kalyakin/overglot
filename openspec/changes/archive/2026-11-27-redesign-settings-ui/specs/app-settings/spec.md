# Spec Delta

## MODIFIED Requirements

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

## ADDED Requirements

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
