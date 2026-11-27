# Spec Delta

## MODIFIED Requirements

### Requirement: Persistent configuration
The system SHALL persist configuration in a user-editable plain-text file under the XDG configuration directory and SHALL apply documented defaults for missing values. Invalid values SHALL be reported and replaced by defaults without preventing startup. Persisted settings SHALL include the dialogue advance mode, history slots, per-slot line capacity, placeholder mode, previous-line dimming, minimum visible time, minimum recognized-text length, maximum concurrent translation requests, translation endpoint, model, streaming enablement, settle time, and growth settle time.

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

#### Scenario: Legacy provider section
- **WHEN** an existing configuration uses the legacy DeepSeek provider section
- **THEN** its values are read and applied, and a later save writes the generic provider section

#### Scenario: Missing provider settings
- **WHEN** no translation endpoint is configured
- **THEN** the DeepSeek preset and its default model are used

### Requirement: Dialogue panel and pacing settings
The settings UI SHALL expose the number of history slots, per-slot line capacity, placeholder mode (`source`, `dots`, or `none`), previous-line dimming, minimum visible time, minimum recognized-text length, maximum concurrent translation requests, settle time, and growth settle time. Values outside supported ranges SHALL be rejected or replaced by defaults, and valid changes SHALL apply without a restart where the pipeline can update live.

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
- **WHEN** the user changes the settle time to zero
- **THEN** subsequent lines are confirmed on the next pipeline tick without a settle wait

#### Scenario: Instant text preset
- **WHEN** the user selects the instant-text preset
- **THEN** settle time and growth settle time are both set to zero and the controls reflect the values

#### Scenario: Growth settle time
- **WHEN** the user changes the growth settle time
- **THEN** subsequent growing lines use the new wait

#### Scenario: Invalid value
- **WHEN** a dialogue setting is outside its supported range
- **THEN** the system reports the invalid value and uses the default instead of failing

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

### Requirement: First-run setup
On first run the system SHALL guide the user through capture permission, on-screen region selection, language pair, translation provider selection, optional credential entry, and OCR models in a dedicated Setup page. The Setup entry SHALL be visible only while at least one required item is incomplete. Translation SHALL NOT start until all required items are complete. A credential-free local endpoint SHALL NOT require a key. Region selection SHALL be available before capture permission is granted.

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

## ADDED Requirements

### Requirement: Translation provider settings
The settings UI SHALL expose the OpenAI-compatible base URL, model, optional API key, streaming toggle, and provider presets. It SHALL validate the base URL and model, apply valid changes without restarting the application, and clear the translation cache when the endpoint or model changes.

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

#### Scenario: Endpoint change invalidates cache
- **WHEN** the user changes the endpoint or model
- **THEN** both translation cache tiers are cleared

#### Scenario: Optional key
- **WHEN** the user leaves the API key empty for a credential-free endpoint
- **THEN** the setting saves and translation can start without an authorization header
