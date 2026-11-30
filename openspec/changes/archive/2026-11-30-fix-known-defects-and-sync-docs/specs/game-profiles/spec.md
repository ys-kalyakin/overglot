# Spec Delta

## MODIFIED Requirements

### Requirement: Launch-time profile activation
The system SHALL provide `overglot launch --profile <name> -- <command...>`. It SHALL activate the profile, ensure capture is running, and then execute the command. The wrapper SHALL wait for the application's replies to profile selection, resume, and capture requests, and SHALL treat capture as confirmed only when the reply reports capture started, restore started, or already active. It SHALL NOT execute the command when profile selection, resume, or capture fails or is not confirmed; those failures SHALL print an actionable error and exit non-zero. It SHALL start the application detached when no instance is running. An unknown profile SHALL fail before the command is executed; an application startup failure SHALL warn and still execute the command.

#### Scenario: Running instance
- **WHEN** `overglot launch --profile "Elden Ring" -- %command%` runs while an instance is active
- **THEN** the instance switches to the profile, resumes capture, and the game command is executed

#### Scenario: No running instance
- **WHEN** the launch wrapper runs with no active instance
- **THEN** it starts the application in a detached process, waits for the control channel, applies the profile, and executes the game

#### Scenario: Unknown profile
- **WHEN** the named profile does not exist
- **THEN** the wrapper prints the available profiles, exits non-zero, and does not execute the game

#### Scenario: Profile switch is rejected
- **WHEN** the running instance rejects the profile switch
- **THEN** the wrapper prints the error, exits non-zero, and does not execute the game

#### Scenario: Capture cannot be confirmed
- **WHEN** the profile switches but the capture request returns an error or no confirmation arrives
- **THEN** the wrapper prints the capture error, exits non-zero, and does not execute the game

#### Scenario: Resume cannot be applied
- **WHEN** the running instance does not confirm that the pipeline resumed
- **THEN** the wrapper prints the error, exits non-zero, and does not execute the game

#### Scenario: Application startup failure
- **WHEN** the application cannot be started
- **THEN** the wrapper prints a warning and still executes the game

#### Scenario: Detached lifetime
- **WHEN** the game exits
- **THEN** the application remains running instead of being terminated with the game's process group

#### Scenario: Command passthrough
- **WHEN** the game command contains arguments or environment variables
- **THEN** the wrapper passes them through unchanged
