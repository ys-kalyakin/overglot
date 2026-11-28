# Spec Delta

## MODIFIED Requirements

### Requirement: Named per-game profiles
The system SHALL maintain named profiles that override a fixed set of game-specific settings — subtitle region, source-language mode, target language, game information, dialogue advance mode, subtitle text reveal mode, static-content idle mode, and translation style — on top of global settings. Provider, credential, OCR models and tuning, capture backend and output, pipeline timing, and overlay appearance SHALL remain global.

#### Scenario: Create a profile
- **WHEN** the user creates a profile named `Elden Ring`
- **THEN** the profile becomes selectable, uses the global defaults for its overrides, and starts with an unconfirmed region and language pair

#### Scenario: Apply overrides
- **WHEN** the active profile sets Japanese-to-Russian, a subtitle region, game notes, manual advance mode, `instant` text reveal, and the `fantasy` translation style
- **THEN** the effective configuration uses those values while the global provider, OCR, capture, timing, and overlay settings stay unchanged

#### Scenario: Global settings are shared
- **WHEN** the user changes the provider or credential while one profile is active
- **THEN** the change applies to every profile and does not create a per-profile copy

#### Scenario: Different styles per profile
- **WHEN** profile A selects `gangster` and profile B selects `military`
- **THEN** each profile keeps its own style and switching between them changes the style used for subsequent translations

#### Scenario: New profile starts from defaults
- **WHEN** the user creates a profile without duplicating another
- **THEN** it does not inherit the previous profile's game information, language pair, translation style, text reveal mode, or region confirmation

#### Scenario: Idle mode is per profile
- **WHEN** the user enables the static-content idle mode for one profile
- **THEN** only that profile has it enabled and the other profiles remain off

### Requirement: Atomic runtime profile switch
Selecting a profile SHALL apply its overrides through the running instance without restarting the application. The switch SHALL reset the active dialogue session, cancel work belonging to the previous session, hide the overlay, and continue with the new profile. The translation cache SHALL NOT be cleared. An invalid profile SHALL leave the previous profile active.

#### Scenario: Switch while running
- **WHEN** the user selects profile B while profile A is translating a line
- **THEN** the pipeline resets, B's region, languages, game information, advance mode, text reveal mode, static-content idle mode, and translation style apply, and the application does not restart

#### Scenario: In-flight result from the previous profile
- **WHEN** a translation requested under profile A arrives after switching to profile B
- **THEN** the result is discarded and is not displayed

#### Scenario: Cache survives the switch
- **WHEN** the user switches from A to B and later back to A and recognizes a line with the same context and style
- **THEN** the earlier translation is reused without a provider request

#### Scenario: Invalid profile at runtime
- **WHEN** the selected profile fails validation
- **THEN** the previous profile remains active and the error is reported

#### Scenario: Active profile is visible
- **WHEN** a profile is active
- **THEN** its name is visible in the tray and in the settings window

## ADDED Requirements

### Requirement: Per-game static-content idle mode
The system SHALL store an explicit static-content idle mode per profile, defaulting to off when absent, and SHALL apply it to the running pipeline on profile switch without a restart. The system SHALL NOT infer or change the mode from observed content.

#### Scenario: Missing mode
- **WHEN** a profile file has no static-content idle mode
- **THEN** the profile uses off and continues without error

#### Scenario: Profile switch
- **WHEN** the active profile changes from idle-off to idle-on or back
- **THEN** the running pipeline uses the new mode without restarting the application

#### Scenario: Duplicate and rename
- **WHEN** a profile is duplicated or renamed
- **THEN** the duplicate copies the mode and the renamed profile preserves it

#### Scenario: Restart restores the mode
- **WHEN** the application restarts after the mode was saved in the active profile
- **THEN** that saved mode is restored

#### Scenario: Explicit mode
- **WHEN** observed content stability suggests a different mode
- **THEN** the pipeline keeps the configured mode
