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

### Requirement: Desktop identity and window icon

The settings window SHALL identify itself to the desktop as the application `overglot`. On Wayland it SHALL use `overglot` as the desktop-entry ID so an installed `overglot.desktop` entry supplies the Overglot icon. On platforms that consume an embedded window icon, it SHALL set the Overglot icon explicitly. The installed desktop entry SHALL declare the same identity and icon.

#### Scenario: Installed Wayland session

- **WHEN** the settings window opens on a Wayland compositor with `overglot.desktop` installed
- **THEN** the window's application ID is `overglot` and the compositor shows the Overglot icon instead of the generic Wayland icon

#### Scenario: Both settings entry points

- **WHEN** the settings window is opened from the tray or by the standalone settings command
- **THEN** it uses the same application identity and window icon

#### Scenario: Native window icon

- **WHEN** the platform supports setting a window icon directly
- **THEN** the settings window carries the embedded Overglot icon

#### Scenario: Installed desktop entry

- **WHEN** the installed `overglot.desktop` entry is inspected
- **THEN** it names the Overglot icon and declares the `overglot` window class for desktop association

#### Scenario: User-local icon cache

- **WHEN** the installer installs the icon into a user-local hicolor theme
- **THEN** it installs the theme index and refreshes the icon cache so the compositor resolves `Icon=overglot` without a session restart

#### Scenario: Build tree without installation

- **WHEN** the application runs from a build tree without an installed desktop entry
- **THEN** it still advertises the `overglot` identity and the compositor's fallback icon applies until the desktop entry is installed
