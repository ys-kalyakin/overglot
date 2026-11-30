# Spec Delta

## ADDED Requirements

### Requirement: Per-profile overlay display mode

Each profile SHALL store an overlay display mode of `panel` or `in_place`. A profile
without a mode SHALL use `panel`. The mode SHALL be independent of the optional overlay
position override: setting or clearing a position SHALL NOT change the mode. The mode
SHALL apply on profile switch and launch, be copied on duplicate, and be preserved on
rename.

#### Scenario: Mode persists

- **WHEN** the user selects in-place mode for a profile
- **THEN** the mode is stored in that profile
- **AND** reloading the profile restores in-place mode

#### Scenario: Legacy profile defaults to panel

- **WHEN** an existing profile has no stored overlay mode
- **THEN** it uses panel mode
- **AND** no migration error is reported

#### Scenario: Mode is independent of position

- **WHEN** the user sets or clears a profile's overlay position override
- **THEN** the profile's display mode is unchanged

#### Scenario: Profile switch applies mode

- **WHEN** the active profile changes
- **THEN** the overlay uses the new profile's display mode
- **AND** content from the previous mode is cleared before new content is shown

#### Scenario: Duplicate and rename

- **WHEN** a profile is duplicated
- **THEN** the duplicate has the same display mode
- **WHEN** a profile is renamed
- **THEN** its display mode is preserved

#### Scenario: Invalid mode

- **WHEN** a stored mode is not `panel` or `in_place`
- **THEN** the profile uses panel mode
- **AND** the invalid value is reported without preventing startup
