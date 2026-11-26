# Spec Delta

## MODIFIED Requirements

### Requirement: Persistent configuration
The system SHALL persist configuration in a user-editable plain-text file under the XDG configuration directory and SHALL apply documented defaults for missing values. Invalid values SHALL be reported and replaced by defaults without preventing startup. Persisted settings SHALL include the dialogue advance mode, history slots, per-slot line capacity, placeholder mode, previous-line dimming, minimum visible time, and maximum concurrent translation requests.

#### Scenario: Restart
- **WHEN** the application restarts after a successful setup
- **THEN** the monitor, region, languages, provider settings, overlay appearance, advance mode, and dialogue history settings are restored

#### Scenario: Malformed configuration
- **WHEN** the configuration file cannot be parsed
- **THEN** the system reports the problem, starts with defaults, and preserves the invalid file for inspection

#### Scenario: Invalid value
- **WHEN** a setting is outside its supported range
- **THEN** the system reports the invalid value and uses the default instead of failing to start

## ADDED Requirements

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
The settings UI SHALL expose the number of history slots, per-slot line capacity, placeholder mode (`source`, `dots`, or `none`), previous-line dimming, minimum visible time, and maximum concurrent translation requests. Values outside supported ranges SHALL be rejected or replaced by defaults, and valid changes SHALL apply without a restart where the pipeline can update live.

#### Scenario: History slots
- **WHEN** the user changes the number of history slots
- **THEN** the panel is laid out again with the new fixed height and keeps its anchor

#### Scenario: Placeholder mode
- **WHEN** the user changes the placeholder mode
- **THEN** pending slots use the new placeholder style

#### Scenario: Concurrency
- **WHEN** the user changes the maximum concurrent translation requests
- **THEN** the new limit applies to subsequent scheduling without restarting the application

#### Scenario: Invalid value
- **WHEN** a dialogue setting is outside its supported range
- **THEN** the system reports the invalid value and uses the default instead of failing
