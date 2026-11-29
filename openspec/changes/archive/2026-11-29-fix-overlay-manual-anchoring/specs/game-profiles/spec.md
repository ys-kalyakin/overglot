# Spec Delta

## ADDED Requirements

### Requirement: Clearing a profile overlay position override
The system SHALL let the user clear the active profile's stored overlay position. Clearing SHALL remove that profile's placement mode, gap, and manual coordinates so the profile follows the global `overlay.placement` and `overlay.gap_px` defaults; every other profile field and every other profile SHALL remain unchanged.

#### Scenario: Clear falls back to global defaults
- **WHEN** the user clears the active profile's overlay position
- **THEN** the profile no longer stores a placement mode, gap, or manual coordinates, and the merged configuration uses the global defaults

#### Scenario: Restart keeps the inherited position
- **WHEN** the application restarts after a profile's position override was cleared
- **THEN** that profile still follows the global placement and gap

#### Scenario: Global changes apply after clearing
- **WHEN** the global placement or gap changes after a profile's override was cleared
- **THEN** the profile uses the new global values without another settings change

#### Scenario: Other profile fields are preserved
- **WHEN** a profile's overlay position is cleared
- **THEN** its language pair, region, style, dialogue settings, filters, and setup state are unchanged

#### Scenario: Other profiles are unaffected
- **WHEN** one profile's overlay position is cleared
- **THEN** every other profile keeps its own stored position

#### Scenario: Manual coordinates are removed
- **WHEN** a profile with a manual position clears its override
- **THEN** those coordinates are no longer available for that profile until a new position is placed or saved
