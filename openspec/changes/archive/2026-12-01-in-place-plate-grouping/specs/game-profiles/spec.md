# Spec Delta

## ADDED Requirements

### Requirement: Per-game in-place line grouping

The system SHALL store the in-place line grouping mode in each profile as `overlay.in_place_grouping`. A profile without the field SHALL use the global value, and the global default SHALL be `background`. The stored mode SHALL apply on profile switch without a restart, survive duplication, rename, and restart, and fall back with a warning when invalid.

#### Scenario: Missing field uses the global value

- **WHEN** the active profile has no stored grouping mode
- **THEN** the effective configuration uses the global `overlay.in_place_grouping` value

#### Scenario: Profile switch applies the mode

- **WHEN** profile A uses `nearby` and profile B uses `background`
- **THEN** switching profiles applies the selected mode to the running pipeline without restarting the application

#### Scenario: Duplicate copies the mode

- **WHEN** the user duplicates a profile
- **THEN** the duplicate stores the same grouping mode as its source

#### Scenario: Rename preserves the mode

- **WHEN** the user renames a profile
- **THEN** its grouping mode is unchanged

#### Scenario: Restart restores the mode

- **WHEN** the application restarts after the mode was saved in the active profile
- **THEN** that saved mode is restored

#### Scenario: New profile starts from the global value

- **WHEN** the user creates a profile without duplicating another
- **THEN** it starts with the global grouping value and does not inherit the previous profile's grouping mode

#### Scenario: Invalid stored value

- **WHEN** a profile contains a grouping mode the application does not recognize
- **THEN** the application uses `background` with a warning and keeps the other profile fields unchanged

## MODIFIED Requirements

### Requirement: Named per-game profiles
The system SHALL maintain named profiles that override a fixed set of game-specific settings — subtitle region, source-language mode, target language, game information, dialogue advance mode, subtitle text reveal mode, static-content idle mode, in-place line grouping mode, overlay placement mode and gap, optional manual overlay coordinates, recognized-text filter patterns, and translation style — on top of global settings. Provider, credential, OCR models and tuning, capture backend and output, pipeline timing, and overlay appearance SHALL remain global.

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
