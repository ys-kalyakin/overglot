# Spec Delta

## MODIFIED Requirements

### Requirement: Named per-game profiles
The system SHALL maintain named profiles that override a fixed set of game-specific settings — subtitle region, source-language mode, target language, game information, dialogue advance mode, subtitle text reveal mode, static-content idle mode, OCR contrast enhancement, in-place line grouping mode, overlay placement mode and gap, optional manual overlay coordinates, recognized-text filter patterns, and translation style — on top of global settings. Provider, credential, OCR models and engine tuning, capture backend and output, pipeline timing, and overlay appearance SHALL remain global.

#### Scenario: Create a profile
- **WHEN** the user creates a profile named `Elden Ring`
- **THEN** the profile becomes selectable, uses the global defaults for its overrides, and starts with an unconfirmed region and language pair

#### Scenario: Apply overrides
- **WHEN** the active profile sets Japanese-to-Russian, a subtitle region, game notes, manual advance mode, `instant` text reveal, OCR contrast enhancement, the `fantasy` translation style, a manual overlay position, and a vehicle-plate filter
- **THEN** the effective configuration uses those values while the global provider, OCR engine tuning, capture, timing, and overlay appearance settings stay unchanged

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
- **THEN** it does not inherit the previous profile's game information, language pair, translation style, text reveal mode, OCR contrast mode, filter patterns, region confirmation, or manual overlay position

#### Scenario: Idle mode is per profile
- **WHEN** the user enables the static-content idle mode for one profile
- **THEN** only that profile has it enabled and the other profiles remain off

## ADDED Requirements

### Requirement: Per-game OCR contrast mode
The system SHALL store a boolean OCR contrast-enhancement mode in each game profile, defaulting to off when absent. Enabling it SHALL apply grayscale contrast normalization to that profile's OCR input; disabling it SHALL leave the captured frame unchanged. The mode SHALL apply on profile switch without restarting, survive duplication, rename, and restart, and SHALL NOT change the global OCR engine tuning.

#### Scenario: Missing field defaults to off
- **WHEN** an existing profile file has no OCR contrast field
- **THEN** the profile uses raw OCR input and reports no error

#### Scenario: Profile switch applies the mode
- **WHEN** profile A enables OCR contrast and profile B disables it
- **THEN** switching profiles changes the OCR input preprocessing without restarting the application

#### Scenario: Duplicate and rename
- **WHEN** a profile with OCR contrast enabled is duplicated or renamed
- **THEN** the contrast mode is preserved

#### Scenario: Restart restores the mode
- **WHEN** the application restarts after OCR contrast was saved in the active profile
- **THEN** the saved mode is restored

#### Scenario: Global tuning is unchanged
- **WHEN** a profile enables OCR contrast
- **THEN** the global OCR confidence, minimum character count, thread count, and detector side limit remain unchanged

#### Scenario: New profile starts from the global default
- **WHEN** the user creates a profile without duplicating another
- **THEN** it starts with the global OCR contrast default and does not inherit the previous profile's mode
