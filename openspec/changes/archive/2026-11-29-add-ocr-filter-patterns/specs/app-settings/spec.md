# Spec Delta

## ADDED Requirements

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

## MODIFIED Requirements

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
