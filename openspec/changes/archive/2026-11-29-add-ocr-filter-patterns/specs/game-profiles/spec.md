# Spec Delta

## ADDED Requirements

### Requirement: Per-game OCR filter patterns

The system SHALL store an ordered list of regular expressions in each game profile, defaulting to an empty list when absent. The list SHALL be applied to recognized text before translation and SHALL change with the active profile. Duplicating a profile SHALL copy its list, and renaming or reselecting a profile SHALL preserve it. The global configuration SHALL keep the value used as the default when creating a new profile.

#### Scenario: Different filters per profile

- **WHEN** profile A filters vehicle plates and profile B filters a HUD label
- **THEN** each profile keeps its own list and switching profiles applies the corresponding filters

#### Scenario: Profile without filters

- **WHEN** a profile file has no filter list
- **THEN** the profile uses an empty list and recognition behaves as before

#### Scenario: Duplicate copies filters

- **WHEN** the user duplicates a profile with filter expressions
- **THEN** the new profile has the same expressions and the source profile is unchanged

#### Scenario: Rename preserves filters

- **WHEN** the user renames a profile
- **THEN** its filter expressions and active selection are preserved

#### Scenario: New profile default

- **WHEN** the user creates a profile without duplicating another
- **THEN** its filter list starts from the global default, which is empty unless configured otherwise

#### Scenario: Profile switch resets the session with new filters

- **WHEN** the active profile changes while capture is running
- **THEN** the new profile's filter list applies to subsequent recognitions in the new session

## MODIFIED Requirements

### Requirement: Named per-game profiles

The system SHALL maintain named profiles that override a fixed set of game-specific settings — subtitle region, source-language mode, target language, game information, dialogue advance mode, subtitle text reveal mode, static-content idle mode, overlay placement mode and gap, optional manual overlay coordinates, recognized-text filter patterns, and translation style — on top of global settings. Provider, credential, OCR models and tuning, capture backend and output, pipeline timing, and overlay appearance SHALL remain global.

#### Scenario: Create a profile

- **WHEN** the user creates a profile named `Elden Ring`
- **THEN** the profile becomes selectable, uses the global defaults for its overrides, and starts with an unconfirmed region and language pair

#### Scenario: Apply overrides

- **WHEN** the active profile sets Japanese-to-Russian, a subtitle region, game notes, manual advance mode, `instant` text reveal, the `fantasy` translation style, a manual overlay position, and a vehicle-plate filter
- **THEN** the effective configuration uses those values while the global provider, OCR, capture, timing, and overlay appearance settings stay unchanged

#### Scenario: Global settings are shared

- **WHEN** the user changes the provider, credential, overlay font, or overlay colors while one profile is active
- **THEN** the change applies to every profile and does not create a per-profile copy

#### Scenario: Different styles per profile

- **WHEN** profile A selects `gangster` and profile B selects `military`
- **THEN** each profile keeps its own style and switching between them changes the style used for subsequent translations

#### Scenario: Different overlay positions per profile

- **WHEN** profile A places the overlay over the subtitles and profile B places it below them
- **THEN** each profile keeps its own mode, gap, and manual coordinates and switching applies the selected position

#### Scenario: New profile starts from defaults

- **WHEN** the user creates a profile without duplicating another
- **THEN** it does not inherit the previous profile's game information, language pair, translation style, text reveal mode, filter patterns, region confirmation, or manual overlay position

#### Scenario: Idle mode is per profile

- **WHEN** the user enables the static-content idle mode for one profile
- **THEN** only that profile has it enabled and the other profiles remain off
