# Spec Delta

## MODIFIED Requirements

### Requirement: Localized interface surfaces

The system SHALL localize user-facing text in the settings window, tray menu, tray status and tooltip, window title, setup checklist, save and download feedback, status chips, banners, confirmations, the translation-history reader, and user-facing dialog or notification messages. Localized text SHALL cover both static labels and messages with inserted values such as a profile name, count, or path.

#### Scenario: Settings window
- **WHEN** the interface language changes while the settings window is open
- **THEN** the visible page, navigation rail, toolbar, window title, and subsequent status messages update without reopening the window

#### Scenario: Tray
- **WHEN** the interface language changes while the runtime is running
- **THEN** tray actions, status, and tooltip are presented in the new language without restarting the application

#### Scenario: Translation history reader
- **WHEN** the interface language changes while the history reader is open
- **THEN** the reader title, controls, entry markers, and empty or error messages update without closing the reader

#### Scenario: Values in messages
- **WHEN** a localized message contains a profile name or a numeric count
- **THEN** the inserted value is preserved and is not translated as part of the message text

#### Scenario: Tray action names remain stable
- **WHEN** the tray menu is localized
- **THEN** selecting an action executes the same behavior as before and translation does not alter control commands
