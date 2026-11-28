# Spec Delta

## ADDED Requirements

### Requirement: Per-profile static-content idle mode setting
The settings UI SHALL expose a per-profile static-content idle mode toggle in the Profiles section, persist it in the active game profile, and apply it to the running pipeline without restarting. The toggle SHALL default to off when the profile does not set it. The UI SHALL explain that enabling it stops OCR and translation while the subtitle content stays static and keeps the last overlay state visible.

#### Scenario: Toggle on
- **WHEN** the user enables the static-content idle mode for the active profile
- **THEN** it is saved to that profile and the pipeline can enter the idle lock without restarting the application

#### Scenario: Toggle off
- **WHEN** the user disables the static-content idle mode for the active profile
- **THEN** the pipeline stops entering the idle lock and sampling returns to the fixed cadence

#### Scenario: Unset mode
- **WHEN** the active profile has no static-content idle mode value
- **THEN** the toggle shows off, the pipeline keeps no idle lock, and no error is reported

#### Scenario: Profile switch
- **WHEN** the active profile changes
- **THEN** the new profile's idle mode applies without restarting the application

#### Scenario: Restart restores the toggle
- **WHEN** the application restarts after the toggle was saved in the active profile
- **THEN** the control and the running pipeline use that saved value

#### Scenario: Per-profile indication
- **WHEN** the user edits the toggle
- **THEN** the UI indicates that the change applies to the active profile

### Requirement: Static-content idle tuning settings
The settings UI SHALL expose the global idle tuning in the Advanced section: the idle enter and unlock thresholds, the text similarity threshold, the consecutive similar passes count, the minimum idle time, and the idle and deep-idle sampling intervals with the fast-detection burst length. Each value SHALL have a documented default and a supported range, SHALL be persisted with the existing debounce-and-save behavior, and SHALL apply to the running pipeline without a restart.

#### Scenario: Tuning applies live
- **WHEN** the user changes an idle tuning value while capture is running
- **THEN** subsequent idle decisions and sampling intervals use the new value without restarting the application

#### Scenario: Out-of-range value
- **WHEN** a tuning value is outside its supported range
- **THEN** an inline error appears next to that setting and the previously persisted value remains in effect

#### Scenario: Defaults
- **WHEN** no idle tuning value has been configured
- **THEN** the documented defaults are used and no error is reported

#### Scenario: Restart restores tuning
- **WHEN** the application restarts after tuning values were saved
- **THEN** the controls and the pipeline use the saved values

#### Scenario: Help explains the tradeoff
- **WHEN** the tuning controls are displayed
- **THEN** the UI explains that a higher unlock threshold and a longer minimum idle time make the lock harder to leave, while the ladder intervals control how quickly sampling slows down and recovers
