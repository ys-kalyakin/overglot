# ui-localization Specification

## Purpose

Provides a complete, switchable interface language for the settings window and desktop integration, with deterministic system-locale detection and translations separated from technical diagnostics.

## Requirements

### Requirement: Complete interface catalogs

The system SHALL provide complete Russian and English catalogs for every user-facing interface string and SHALL render the selected catalog consistently. Adding a third language SHALL NOT require changing UI call sites. A missing key or an untranslated entry in an enabled language SHALL be treated as a build or test failure, not as a reason to display a key, an empty label, or a missing-glyph box.

#### Scenario: Both languages are complete
- **WHEN** the test suite compares the Russian and English catalogs
- **THEN** both catalogs contain the same keys and every key has non-empty text

#### Scenario: Selected language is used consistently
- **WHEN** the interface language is English
- **THEN** settings navigation, page titles, controls, help text, buttons, status chips, and error summaries are presented in English

#### Scenario: No key leaks into the interface
- **WHEN** a catalog lookup is executed for any user-facing label
- **THEN** the result is human-readable text and not an internal key or placeholder identifier

### Requirement: Interface language selection

The system SHALL provide a global interface-language setting with the values `system`, `ru`, and `en`. The stored value SHALL be independent of the resolved language. The settings window SHALL expose a labeled selector with a System option, Russian, and English, and a valid change SHALL apply without restarting the application. The interface language SHALL be global and SHALL NOT be stored in game profiles.

#### Scenario: Choose English
- **WHEN** the user selects English in the interface-language selector
- **THEN** the setting is saved as `en` and the open settings window and the running tray use English immediately

#### Scenario: Choose Russian
- **WHEN** the user selects Russian
- **THEN** the setting is saved as `ru` and subsequent interface rendering uses Russian immediately

#### Scenario: Choose System
- **WHEN** the user selects System while the process locale resolves to English or Russian
- **THEN** the setting is saved as `system` and the resolved language is applied without storing the resolved value

#### Scenario: Profile independence
- **WHEN** the user switches the active game profile
- **THEN** the interface language remains the global selection and does not change with the profile

#### Scenario: Persisted selection
- **WHEN** the application restarts after a language was selected
- **THEN** the selector shows the saved value and the interface uses its resolved language

### Requirement: System locale resolution

The system SHALL resolve the `system` value from the process locale environment, checking `LC_ALL`, then `LC_MESSAGES`, then `LANG`. It SHALL recognize common forms such as `ru_RU.UTF-8`, `ru-RU`, `en_US.UTF-8`, and `en-GB`, using the language part before the region. It SHALL use Russian when the locale is unset, `C`/`POSIX`, or a language without a complete catalog. Detection SHALL be deterministic and SHALL NOT require a network request or a desktop-specific service.

#### Scenario: Russian locale
- **WHEN** the setting is `system` and `LANG=ru_RU.UTF-8` is the effective locale
- **THEN** the interface is Russian

#### Scenario: English locale
- **WHEN** the setting is `system` and `LC_ALL=en_US.UTF-8` overrides `LANG`
- **THEN** the interface is English because `LC_ALL` has priority

#### Scenario: Unsupported locale
- **WHEN** the setting is `system` and the effective locale names a language other than Russian or English
- **THEN** the interface is Russian and no error is shown

#### Scenario: Unset locale
- **WHEN** the setting is `system` and no locale variable is set
- **THEN** the interface is Russian and no error is shown

#### Scenario: Locale is not persisted as resolved language
- **WHEN** the application starts with `system` and a Russian locale
- **THEN** the configuration still contains `system`, so a later locale change can take effect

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

### Requirement: Stable status codes and technical detail

The runtime's control status SHALL use stable, language-independent status identifiers and an optional raw error detail. The tray and settings window SHALL render localized labels from those identifiers. Technical logs, raw engine or provider diagnostics, and the content of the error detail SHALL NOT be translated; a localized label MAY precede the raw detail.

#### Scenario: Status is localized in both surfaces
- **WHEN** the pipeline reports the same status identifier to the tray and the settings window
- **THEN** both display the same localized label for the resolved language

#### Scenario: Error detail stays actionable
- **WHEN** a translation or OCR failure includes a raw technical message
- **THEN** the interface shows a localized error context and the raw message unchanged

#### Scenario: Unknown status identifier
- **WHEN** the settings window receives a status identifier it does not recognize
- **THEN** it displays the raw identifier instead of an empty or misleading translated label

#### Scenario: Language change does not change status
- **WHEN** the interface language changes while the pipeline is running
- **THEN** the reported status identifier remains the same and only its displayed label changes

### Requirement: Language isolation from translation behavior

The interface language SHALL be separate from the translation source language, translation target language, and translation style. Changing the interface language SHALL NOT modify profiles, initiate captures, send translation requests, clear the translation cache, or alter cached-entry identity.

#### Scenario: Change interface language
- **WHEN** the user changes the interface language on the settings window
- **THEN** the profile's source and target languages, game notes, translation style, and cache remain unchanged

#### Scenario: Target-language labels
- **WHEN** the interface language changes
- **THEN** the target-language picker labels may be localized, while the stored language code and translation behavior stay unchanged

### Requirement: Invalid or legacy language value

The system SHALL load a missing `[ui]` section or missing `language` key as `system`. It SHALL replace an unrecognized language value with `system`, report a configuration warning, and continue startup. It SHALL NOT rewrite unrelated profile fields while handling the invalid value.

#### Scenario: Legacy configuration
- **WHEN** an existing configuration has no `[ui]` section
- **THEN** the application starts with `system`, reports no error, and detects the language from the locale

#### Scenario: Unknown value
- **WHEN** the configuration contains an unsupported interface-language value
- **THEN** the application uses `system`, reports a warning naming the field, and starts normally

#### Scenario: Invalid value does not break startup
- **WHEN** the interface language is invalid and the locale is unusable
- **THEN** the interface falls back to Russian and the rest of the application starts normally
