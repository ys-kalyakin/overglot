# desktop-integration Specification

## Purpose

Detects the running desktop environment, exposes independently selectable capture and overlay backends, and chooses a working combination or fails with actionable guidance.

## Requirements

### Requirement: Capability-based backend selection
The system SHALL probe the desktop session for capture and overlay capabilities at startup and SHALL select one capture backend and one overlay backend that together satisfy the required behavior. On a KDE Plasma Wayland session it SHALL prefer portal-based monitor capture and a layer-shell overlay.

#### Scenario: Supported KDE Wayland session
- **WHEN** the application starts on KDE Plasma 6 Wayland with the required portal and layer-shell capabilities available
- **THEN** it selects portal capture and the layer-shell overlay and reports both selected backends in its status output

#### Scenario: Missing overlay capability
- **WHEN** the session supports capture but no overlay backend can render above normal windows
- **THEN** the application starts no capture pipeline and reports which capability is missing with guidance to use a supported compositor

### Requirement: Manual backend override
The configuration SHALL allow the user to force a capture backend and an overlay backend independently. If a forced backend is unavailable or incompatible with the session, the system SHALL fail startup with a specific error instead of silently selecting another backend.

#### Scenario: Unavailable forced backend
- **WHEN** the configuration forces a backend that the current session does not provide
- **THEN** startup stops before any capture begins and the error names the forced backend and the missing capability

#### Scenario: Independent selection
- **WHEN** the configuration selects a capture backend and an overlay backend from different providers
- **THEN** the system validates and runs that combination without requiring a single combined compositor plugin

### Requirement: Unsupported environments are explicit
The application SHALL limit itself to sessions for which a supported backend combination exists and SHALL NOT present unsupported sessions as usable, including X11 and compositors without the overlay capability.

#### Scenario: X11 session
- **WHEN** the application starts in an X11 session
- **THEN** it reports that the session is unsupported, does not start capture, and does not present the overlay as available

#### Scenario: Unsupported compositor
- **WHEN** the application starts on a Wayland compositor without a supported overlay backend
- **THEN** it reports the unsupported compositor and lists the currently supported environment
