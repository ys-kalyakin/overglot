# Spec Delta

## ADDED Requirements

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
