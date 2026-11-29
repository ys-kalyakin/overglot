# Spec Delta

## MODIFIED Requirements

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
