# Spec Delta

## ADDED Requirements

### Requirement: Per-game subtitle text reveal
The system SHALL store an explicit subtitle text reveal mode per profile, `typewriter` or `instant`, defaulting to `typewriter` when absent, and SHALL derive the effective settle and growth waits from it. `instant` SHALL set both effective waits to zero; `typewriter` SHALL use the global settle and growth values. The system SHALL NOT infer or change the mode from observed timing.

#### Scenario: Instant profile
- **WHEN** the active profile's mode is `instant` and a complete line is recognized
- **THEN** the line is confirmed on the next pipeline tick without a settle wait, and a growing line receives no growth wait

#### Scenario: Typewriter profile
- **WHEN** the active profile's mode is `typewriter`
- **THEN** the effective settle and growth waits are the global configured values

#### Scenario: Missing mode
- **WHEN** a profile file has no text reveal mode
- **THEN** the profile uses `typewriter` and continues to use the global waits without error

#### Scenario: Duplicate and rename
- **WHEN** a profile is duplicated or renamed
- **THEN** the duplicate copies the mode and the renamed profile preserves it

#### Scenario: Profile switch
- **WHEN** the active profile changes from `typewriter` to `instant` or back
- **THEN** subsequent lines use the new effective waits without restarting the application

#### Scenario: Explicit mode
- **WHEN** observed OCR timing suggests a different reveal style
- **THEN** the pipeline keeps the configured mode

## MODIFIED Requirements

### Requirement: Named per-game profiles
The system SHALL maintain named profiles that override a fixed set of game-specific settings — subtitle region, source-language mode, target language, game information, dialogue advance mode, subtitle text reveal mode, and translation style — on top of global settings. Provider, credential, OCR models and tuning, capture backend and output, pipeline timing, and overlay appearance SHALL remain global.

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

### Requirement: Profile persistence and migration
The system SHALL persist profiles as owner-only TOML files under the XDG configuration directory and SHALL persist the active profile in the global configuration. It SHALL migrate an existing version-1 configuration into a `default` profile without losing values. An unreadable or invalid profile SHALL be reported and SHALL NOT prevent startup.

#### Scenario: Restart restores the active profile
- **WHEN** the application restarts after selecting a profile
- **THEN** that profile is active and its region, languages, game information, advance mode, text reveal mode, and translation style are restored

#### Scenario: Migrate a version-1 configuration
- **WHEN** the application loads a configuration written before profiles existed
- **THEN** its region, languages, game information, advance mode, and setup confirmations become the `default` profile with the `neutral` translation style and the `typewriter` text reveal mode, and the global settings are preserved

#### Scenario: Corrupt active profile at startup
- **WHEN** the active profile cannot be read or parsed at startup
- **THEN** the application reports the problem, starts with `default`, and does not overwrite the unreadable file

#### Scenario: Invalid profile selected at runtime
- **WHEN** a profile fails validation while another profile is active
- **THEN** the previous profile stays active, the error is reported, and the application keeps running

#### Scenario: Owner-only storage
- **WHEN** a profile file and its directory are created
- **THEN** the file has mode `0600` and the directory has mode `0700`

### Requirement: Atomic runtime profile switch
Selecting a profile SHALL apply its overrides through the running instance without restarting the application. The switch SHALL reset the active dialogue session, cancel work belonging to the previous session, hide the overlay, and continue with the new profile. The translation cache SHALL NOT be cleared. An invalid profile SHALL leave the previous profile active.

#### Scenario: Switch while running
- **WHEN** the user selects profile B while profile A is translating a line
- **THEN** the pipeline resets, B's region, languages, game information, advance mode, text reveal mode, and translation style apply, and the application does not restart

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
