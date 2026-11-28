# Spec Delta

## ADDED Requirements

### Requirement: Capture permission state for the selected monitor

The Capture page SHALL show whether capture permission applies to the selected game monitor, whether a new grant is needed after a monitor change, and whether a start is in progress. It SHALL surface a failed control request and SHALL NOT state that it is waiting for a system dialog when the request was not delivered.

#### Scenario: Monitor change is saved

- **WHEN** the user selects a different explicit game monitor
- **THEN** the setting is saved, the permission chip changes to a needs-renewal state, and the page explains that capture must be granted again for the new monitor

#### Scenario: Capture request is delivered

- **WHEN** the user presses **Запросить захват** and the running instance accepts the request
- **THEN** the page reports that capture is starting or waiting for the system dialog until the runtime reports success, an error, or a timeout

#### Scenario: Runtime is unreachable

- **WHEN** the settings window cannot deliver the capture request to the running instance
- **THEN** the page shows a connection error and does not claim that a system dialog is pending

#### Scenario: Grant is refreshed externally

- **WHEN** the runtime stores or clears the capture grant while the settings window is open
- **THEN** the permission state on the page is refreshed without requiring the window to be reopened

#### Scenario: Same monitor already capturing

- **WHEN** the user requests capture for a monitor that is already being captured
- **THEN** the page reports that capture is already active on that monitor instead of waiting for a new dialog

### Requirement: Capture permission setup follows the selected monitor

The setup checklist SHALL mark capture permission incomplete when a monitor change clears the grant, and SHALL mark it complete again after a successful grant for the selected monitor. It SHALL NOT treat a grant for a different monitor as satisfying the selected monitor.

#### Scenario: Monitor change reopens the setup item

- **WHEN** the user selects a different game monitor and the previous grant is cleared
- **THEN** the setup checklist shows capture permission as incomplete until a new grant succeeds

#### Scenario: Successful regrant completes the item

- **WHEN** the user grants capture for the selected monitor after a monitor change
- **THEN** the setup checklist marks capture permission complete and the pipeline can start
