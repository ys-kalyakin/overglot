# Spec Delta

## ADDED Requirements

### Requirement: Overlay font family control

The Overlay page SHALL provide a font family picker with a System default option and the installed font families. It SHALL show a saved family even when that family is not installed, SHALL update the live preview immediately on selection, and SHALL persist valid selections through the normal auto-save flow.

#### Scenario: Picker contents

- **WHEN** the user opens the font family picker
- **THEN** it offers a System default option and the installed font families, with the current selection indicated

#### Scenario: System default selected

- **WHEN** the user selects the System default option
- **THEN** the overlay setting no longer names a specific family and preview and live overlay use the system sans-serif default

#### Scenario: Installed family selected

- **WHEN** the user selects an installed font family
- **THEN** the preview updates immediately, the selection is auto-saved, and the live overlay uses it without a restart

#### Scenario: Saved family is not installed

- **WHEN** the configuration names a family that is not installed on this system
- **THEN** the picker still shows that name, explains that a fallback font is in use, and allows selecting another family or the System default

### Requirement: Settings window close and reopen

The settings window opened from the running application SHALL run as a separate process, so closing it SHALL NOT stop capture, translation, the overlay, or the tray. A later open request SHALL open a fresh settings window without restarting the application. Saved settings SHALL apply to the running application through its control channel. The standalone settings command SHALL exit when its window closes.

#### Scenario: Close runtime settings

- **WHEN** the user closes a settings window opened from the tray
- **THEN** only that window and its process end, while capture, translation, the overlay, and the tray continue

#### Scenario: Reopen runtime settings

- **WHEN** the user opens settings again from the tray after closing it
- **THEN** a new settings window opens with the current configuration and the application does not restart

#### Scenario: Apply a saved change

- **WHEN** the user changes the overlay font in a settings window opened from the tray
- **THEN** the running overlay receives the saved change without restarting

#### Scenario: Standalone command

- **WHEN** `overglot settings` was started directly with no running application and its window closes
- **THEN** the command exits

### Requirement: Font family preset and reset behavior

Overlay presets SHALL preserve the selected font family. The Text group reset and the full Overlay reset SHALL restore the system default family, and the preview SHALL reflect the result immediately.

#### Scenario: Preset keeps the font

- **WHEN** the user applies an overlay preset while a custom font family is selected
- **THEN** the preset values apply and the font family remains selected

#### Scenario: Text group reset

- **WHEN** the user resets the Text group
- **THEN** the font family returns to the system default along with the text size and color defaults

#### Scenario: Full overlay reset

- **WHEN** the user resets the whole Overlay section
- **THEN** the font family returns to the system default and the preview shows the default text rendering
