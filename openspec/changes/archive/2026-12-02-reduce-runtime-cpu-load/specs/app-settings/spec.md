# Spec Delta

## ADDED Requirements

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

## MODIFIED Requirements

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
