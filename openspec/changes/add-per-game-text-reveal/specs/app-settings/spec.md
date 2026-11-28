# Spec Delta

## ADDED Requirements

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

## MODIFIED Requirements

### Requirement: Dialogue panel and pacing settings
The settings UI SHALL expose the number of history slots, per-slot line capacity, placeholder mode (`source`, `dots`, or `none`), previous-line dimming, minimum visible time, minimum recognized-text length, maximum concurrent translation requests, and the global settle and growth times used by typewriter profiles. Values outside supported ranges SHALL be rejected or replaced by defaults, and valid changes SHALL apply without a restart where the pipeline can update live.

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
