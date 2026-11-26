# Spec Delta

## MODIFIED Requirements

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

## ADDED Requirements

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
