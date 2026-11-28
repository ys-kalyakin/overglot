# Spec Delta

## MODIFIED Requirements

### Requirement: Capture permission state for the selected monitor
The Capture page SHALL show whether capture permission applies to the selected game monitor, whether a new grant is needed after a monitor change or a lost/stale capture session, and whether a request is pending. It SHALL consume the request outcome, refresh the runtime-owned state without requiring user input, and SHALL NOT claim to wait for a system dialog when the request did not start one. A single action press after a failure SHALL either open the system dialog or report why it could not.

#### Scenario: Monitor change is saved
- **WHEN** the user selects a different explicit game monitor
- **THEN** the setting is saved, the permission chip changes to a needs-renewal state immediately, and the page explains that capture must be granted again for the new monitor

#### Scenario: Capture request is delivered
- **WHEN** the user presses **Запросить захват** and the running instance accepts the request
- **THEN** the page reports the runtime outcome: a fresh request is starting, the healthy configured monitor is already active, or a specific error prevented the start

#### Scenario: Monitor changes while a start is pending
- **WHEN** the user changes the monitor while the page is waiting for an earlier start or dialog
- **THEN** the page leaves the waiting state, shows the needs-renewal state, and the next press replaces the superseded attempt with a fresh dialog for the new monitor

#### Scenario: Request after a lost or stale session
- **WHEN** the runtime has cleared the grant because a start stalled, a session went silent, or permission was lost
- **THEN** the page shows the needs-renewal state and one press asks the runtime for a fresh capture request without requiring an application restart

#### Scenario: Pending request refreshes itself
- **WHEN** a capture request is pending and the user does not move the pointer or click
- **THEN** the page refreshes its status and permission state on its own until the runtime reports success, an error, or a timeout

#### Scenario: Runtime is unreachable
- **WHEN** the settings window cannot deliver the capture request to the running instance
- **THEN** the page shows a connection error and does not claim that a system dialog is pending

#### Scenario: Grant is refreshed externally
- **WHEN** the runtime stores or clears the capture grant while the settings window is open
- **THEN** the permission state on the page is refreshed without requiring the window to be reopened

#### Scenario: Same monitor already capturing
- **WHEN** the user requests capture for a monitor that a healthy session is already capturing
- **THEN** the page reports that capture is already active on that monitor instead of waiting for a new dialog

#### Scenario: No restart is required
- **WHEN** the user requests capture after a monitor change or after the runtime clears a stale grant
- **THEN** the system dialog opens or the page shows an actionable error without restarting the application or reopening the settings window
