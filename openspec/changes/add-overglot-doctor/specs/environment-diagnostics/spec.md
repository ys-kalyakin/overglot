# Spec Delta

## Purpose

Provides a read-only diagnosis of the KDE Wayland environment, setup state, and backend prerequisites so users can fix configuration and maintainers can interpret reports without guessing.

## ADDED Requirements

### Requirement: Read-only doctor command

The application SHALL provide `overglot doctor`, which inspects the current machine and exits without changing runtime or persistent state. It SHALL NOT open portal dialogs, start capture, download or delete models, write configuration, or contact translation providers.

#### Scenario: Normal run

- **WHEN** the user runs `overglot doctor`
- **THEN** it prints check results and does not start capture, open a dialog, or modify configuration or model files

#### Scenario: Provider check is local

- **WHEN** the doctor checks the primary translation provider
- **THEN** it uses local configuration and credential presence only and makes no provider request

### Requirement: Session and portal checks

The doctor SHALL report whether the current session is supported Wayland/KDE, whether the XDG Desktop Portal service is reachable, and whether the KDE ScreenCast backend is available. Missing or unsupported pieces SHALL be reported with the capability or service name and remediation guidance.

#### Scenario: Supported session

- **WHEN** the doctor runs on KDE Plasma Wayland with the portal and ScreenCast backend available
- **THEN** the session and portal checks pass

#### Scenario: Unsupported session

- **WHEN** the doctor runs outside KDE Wayland
- **THEN** the session check fails, names the unsupported environment, and does not attempt a portal request

#### Scenario: Portal unavailable

- **WHEN** the portal service or KDE ScreenCast backend cannot be reached
- **THEN** the portal check fails and names the missing service or package group

### Requirement: Capture toolchain checks

The doctor SHALL verify that `gst-launch-1.0` is executable and that the `pipewiresrc`, `videorate`, `videoconvert`, and `fdsink` plugins are available. A missing command or plugin SHALL be reported as a failure naming the missing piece.

#### Scenario: Complete toolchain

- **WHEN** the required command and plugins are installed
- **THEN** the capture toolchain check passes

#### Scenario: Missing command

- **WHEN** `gst-launch-1.0` is not on `PATH`
- **THEN** the check fails and explains which package family provides GStreamer tools

#### Scenario: Missing plugin

- **WHEN** one required GStreamer plugin is absent
- **THEN** the check fails and names that plugin

### Requirement: Setup and local asset checks

The doctor SHALL report configuration parse warnings, region and language confirmation state, OCR model verification, English lexicon state, required font availability, and stored capture grant presence. A missing or corrupt required asset SHALL be a failure; an optional, recoverable, or unverifiable condition SHALL be a warning.

#### Scenario: Ready setup

- **WHEN** configuration, models, lexicon, fonts, and capture grant are usable
- **THEN** the setup checks pass

#### Scenario: Missing or corrupt models

- **WHEN** OCR models are missing, partial, or corrupt
- **THEN** the model check fails and points to Download / repair

#### Scenario: Configuration warnings

- **WHEN** the configuration parsed with warnings or an old profile needs review
- **THEN** the config check reports a warning without hiding the parsed values

#### Scenario: Grant presence is not validity

- **WHEN** a stored capture grant exists
- **THEN** the grant check reports it as present and states that only a capture session can validate it

### Requirement: Output and backend checks

The doctor SHALL enumerate outputs and report configured monitor presence, scale factor, layer-shell availability, KWin capture-exclusion availability, and whether the active overlay mode and placement can run with the current backend. A missing configured monitor SHALL be a failure. Ambiguous output, fractional scale, and missing exclusion are warnings unless the active profile cannot run at all, in which case the overlay check is a failure.

#### Scenario: Usable output

- **WHEN** the configured output is present and the active overlay mode can run
- **THEN** the output and overlay checks pass

#### Scenario: Missing configured output

- **WHEN** the configured monitor is not currently reported by the compositor
- **THEN** the output check fails and names the missing connector

#### Scenario: Ambiguous output

- **WHEN** several outputs match and no configured monitor disambiguates them
- **THEN** the output check warns and asks the user to set Game monitor

#### Scenario: Exclusion required but unavailable

- **WHEN** the active profile uses Overlay, Manual overlap, or In place and KWin capture exclusion is unavailable
- **THEN** the overlay check fails and suggests Panel with Below or Above

### Requirement: Result contract and exit codes

The doctor SHALL print one result per check with a stable check identifier, status (`ok`, `warning`, or `failure`), a human-readable message, and remediation guidance when needed. It SHALL exit `0` when no required check fails, `1` when at least one required check fails, and `2` for invalid command arguments.

#### Scenario: All checks pass

- **WHEN** every check passes
- **THEN** the command exits `0`

#### Scenario: Warnings only

- **WHEN** some checks warn but none fail
- **THEN** the command exits `0` and keeps the warnings visible

#### Scenario: Required failure

- **WHEN** at least one required check fails
- **THEN** the command exits `1` and lists the failed checks

#### Scenario: Invalid arguments

- **WHEN** the user passes an unsupported doctor option
- **THEN** the command exits `2` and prints usage

### Requirement: Secret redaction

The doctor SHALL NOT print API keys, authorization keys, portal restore tokens, or other registered secrets in its output. Presence SHALL be reported only as configured or missing.

#### Scenario: Credentials configured

- **WHEN** the configuration contains provider keys and a capture token
- **THEN** the output reports their presence without printing their values

### Requirement: Bounded execution

Each doctor check SHALL have a timeout so a hung service, command, or compositor does not block the command indefinitely. A timed-out check SHALL be reported as a warning or failure instead of hanging or passing.

#### Scenario: Hung portal probe

- **WHEN** the portal service does not answer within the check timeout
- **THEN** the portal check reports a timeout failure and the doctor continues with the remaining checks

#### Scenario: Total completion

- **WHEN** several checks time out
- **THEN** the doctor still finishes and exits according to the required failures
