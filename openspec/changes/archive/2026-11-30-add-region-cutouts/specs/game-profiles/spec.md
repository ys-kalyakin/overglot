# Spec Delta

## ADDED Requirements

### Requirement: Per-profile cutouts

The saved subtitle region of each profile SHALL include its cutouts. Switching profiles SHALL apply the active profile's base rectangle and cutouts together. Duplicating a profile SHALL copy its cutouts. A profile without a cutout list SHALL load with no cutouts; an invalid cutout list SHALL be ignored with a warning while the base region remains.

#### Scenario: Cutouts are per profile

- **WHEN** profile A has a cutout and profile B has none
- **THEN** switching between them applies each profile's own base region and cutouts

#### Scenario: Cutouts persist across restart

- **WHEN** the application restarts with an active profile that has cutouts
- **THEN** the same cutouts are applied

#### Scenario: Duplicate copies cutouts

- **WHEN** the user duplicates a profile with cutouts
- **THEN** the new profile has the same base region and cutouts

#### Scenario: Older profile has no cutouts

- **WHEN** a profile file written before cutouts existed is loaded
- **THEN** its base region is applied with no cutouts

#### Scenario: Invalid cutouts are ignored

- **WHEN** a profile's cutout list is invalid
- **THEN** the base region remains valid, no cutouts are applied, and the problem is reported
