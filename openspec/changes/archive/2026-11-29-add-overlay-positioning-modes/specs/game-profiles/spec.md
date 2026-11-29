# Spec Delta

## MODIFIED Requirements

### Requirement: Named per-game profiles
The system SHALL maintain named profiles that override a fixed set of game-specific settings — subtitle region, source-language mode, target language, game information, dialogue advance mode, subtitle text reveal mode, static-content idle mode, overlay placement mode and gap, optional manual overlay coordinates, and translation style — on top of global settings. Provider, credential, OCR models and tuning, capture backend and output, pipeline timing, and overlay appearance SHALL remain global.

#### Scenario: Create a profile
- **WHEN** the user creates a profile named `Elden Ring`
- **THEN** the profile becomes selectable, uses the global defaults for its overrides, and starts with an unconfirmed region and language pair

#### Scenario: Apply overrides
- **WHEN** the active profile sets Japanese-to-Russian, a subtitle region, game notes, manual advance mode, `instant` text reveal, the `fantasy` translation style, and a manual overlay position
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
- **THEN** it does not inherit the previous profile's game information, language pair, translation style, text reveal mode, region confirmation, or manual overlay position

#### Scenario: Idle mode is per profile
- **WHEN** the user enables the static-content idle mode for one profile
- **THEN** only that profile has it enabled and the other profiles remain off

## ADDED Requirements

### Requirement: Per-profile overlay positioning
The system SHALL store placement mode, gap, and optional manual coordinates in each profile. A profile without an `[overlay]` positioning block SHALL use the global `overlay.placement` and `overlay.gap_px` defaults until its positioning is edited. Manual coordinates SHALL be logical output pixels and SHALL be preserved across duplication, rename, restart, and profile switch; invalid values SHALL fall back with a warning.

#### Scenario: Missing positioning block
- **WHEN** an existing profile file has no `[overlay]` positioning block
- **THEN** the profile uses the global placement and gap defaults without an error and keeps them until positioning is edited

#### Scenario: Position persists
- **WHEN** the user saves a manual position in the active profile
- **THEN** the mode, gap, and coordinates are written to that profile's TOML and restored after restart

#### Scenario: Duplicate copies the position
- **WHEN** the user duplicates a profile
- **THEN** the duplicate has the same placement mode, gap, and manual coordinates as the source

#### Scenario: Rename preserves the position
- **WHEN** the user renames a profile
- **THEN** its placement mode, gap, and manual coordinates are unchanged

#### Scenario: Profile switch applies the position
- **WHEN** the active profile changes
- **THEN** the new profile's placement mode, gap, and manual coordinates apply to the visible overlay without restarting the application

#### Scenario: Manual mode without coordinates
- **WHEN** a profile file selects `manual` placement but has no valid `manual_x`/`manual_y` pair
- **THEN** the system reports a configuration warning and uses `below` placement for that profile

#### Scenario: Invalid coordinates
- **WHEN** a profile file contains negative, non-finite, or out-of-range manual coordinates
- **THEN** the system reports the invalid values, drops the manual position, and keeps the rest of the profile usable

#### Scenario: New profile gets global defaults
- **WHEN** a new profile is created while the global configuration has a non-default `below`/`above` placement or gap
- **THEN** the new profile starts with that placement and gap and no manual coordinates

#### Scenario: Older profile files remain readable
- **WHEN** a profile written before positioning existed is loaded
- **THEN** it loads without error and uses the global positioning defaults until the user changes its position
