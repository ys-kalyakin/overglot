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

### Requirement: KWin capture exclusion for overlay surfaces
On KWin Wayland the system SHALL mark the overlay's layer-shell windows as excluded from ScreenCast before showing a panel that can cover the OCR region, using KWin's `excludeFromCapture` property. It SHALL keep the integration active only while overlap is needed and SHALL remove it when the application exits or returns to adjacent placement. A confirmation SHALL be valid only when it is newer than the mark recorded before the surface was created; a report from an earlier surface SHALL NOT satisfy the gate. When the capability is unavailable, the system SHALL report it and SHALL NOT allow placement that covers the OCR region.

#### Scenario: Supported KWin session
- **WHEN** the session provides KWin scripting and the `excludeFromCapture` property
- **THEN** every overlay window is marked as excluded before an overlapping panel is shown and capture frames contain no translation text

#### Scenario: Overlay window created later
- **WHEN** the overlay surface is recreated while an overlapping position is active
- **THEN** the new window is marked as excluded and verified before it is shown

#### Scenario: Stale report from an earlier surface
- **WHEN** KWin has already reported an excluded overlay for a previous surface and a new surface is created
- **THEN** the earlier report does not release the new surface, and the overlay waits for a newer excluded report or reports that exclusion was not confirmed

#### Scenario: No newer confirmation before the deadline
- **WHEN** no excluded report newer than the recorded mark arrives before the wait deadline
- **THEN** the overlapping panel is not released, the failure is reported, and capture is not resumed over the visible panel

#### Scenario: Leaving overlapping placement
- **WHEN** the active profile returns to `below` or `above`
- **THEN** the overlay is destroyed, the KWin integration is unloaded, and the adjacent panel remains visible to other screencasts

#### Scenario: Positioning session ends
- **WHEN** the positioning session closes
- **THEN** the integration is unloaded unless the saved position still needs an overlapping panel

#### Scenario: Unsupported compositor
- **WHEN** the session is not KWin or the compositor lacks the exclusion capability
- **THEN** the system reports that overlapping placement is unavailable, keeps `below` and `above` working, and does not show a panel over the OCR region

#### Scenario: KWin scripting fails
- **WHEN** the exclusion script cannot be loaded or the property cannot be set
- **THEN** the system reports the failure, does not show an overlapping panel, and leaves the saved position unchanged

#### Scenario: Exclusion is lost while running
- **WHEN** the excluded property disappears while an overlapping panel is visible
- **THEN** the system hides the overlapping panel before the next OCR sample and reports the failure

#### Scenario: Cleanup on exit
- **WHEN** the application exits
- **THEN** the KWin integration is unloaded and no exclusion state or script remains

#### Scenario: Diagnostics report the capability
- **WHEN** the application reports its desktop capabilities
- **THEN** it states whether capture exclusion for the overlay is available
