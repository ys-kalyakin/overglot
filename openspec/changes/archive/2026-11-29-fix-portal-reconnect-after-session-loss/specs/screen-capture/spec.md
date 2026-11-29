# Spec Delta

## ADDED Requirements

### Requirement: Fresh portal connection per capture attempt
The system SHALL create a dedicated D-Bus session connection and ScreenCast proxy for every portal capture attempt. It SHALL NOT reuse a process-global portal connection across attempts, and a later reconnect SHALL be able to start even after an earlier portal thread has exited.

#### Scenario: Reconnect after stream loss
- **WHEN** a capture session ends and the user requests capture again with a valid restore token
- **THEN** the new attempt uses a fresh D-Bus connection and starts without hanging or requiring an application restart

#### Scenario: Second session in the same process
- **WHEN** two portal capture sessions are started sequentially in one process
- **THEN** both sessions open, deliver frames, and close independently

#### Scenario: Connection setup failure
- **WHEN** the session bus cannot be reached while setting up a portal attempt
- **THEN** the attempt returns an actionable error and a later request can retry

### Requirement: Bounded cancellable portal setup
Portal connection creation, proxy construction, and session creation SHALL be bounded by a setup deadline of at most 10 seconds and SHALL observe attempt cancellation. A setup timeout or cancellation SHALL end the attempt without blocking the runtime thread or leaking a portal thread into later attempts.

#### Scenario: Portal is unresponsive during setup
- **WHEN** the portal does not answer connection or session setup
- **THEN** the attempt ends with an error within the setup deadline and the next request can start cleanly

#### Scenario: Attempt is superseded
- **WHEN** the user requests capture again while an earlier setup is still pending
- **THEN** the earlier setup is cancelled, its portal thread exits, and only the new attempt proceeds

#### Scenario: Runtime stays responsive
- **WHEN** a portal setup hangs or is cancelled
- **THEN** the runtime thread continues processing commands and does not block on joining an unresponsive portal thread
