# Spec Delta

## ADDED Requirements

### Requirement: Overlay position source and reset
The Overlay page SHALL show whether the effective placement and gap come from the active profile or from global defaults. When the active profile overrides them, the page SHALL offer an explicit action that clears the profile's stored position, including manual coordinates, so the global defaults apply without restarting the application.

#### Scenario: Profile override is identified
- **WHEN** the active profile stores an overlay position that differs from the global defaults
- **THEN** the Position group labels the effective position as a profile override and shows its mode, gap, and manual coordinates when present

#### Scenario: Global defaults are identified
- **WHEN** the active profile has no stored overlay position
- **THEN** the Position group labels the effective position as coming from the global defaults

#### Scenario: Clear the profile override
- **WHEN** the user confirms the clear-override action
- **THEN** the profile's stored placement, gap, and manual coordinates are removed, the page shows the global defaults, and the live overlay moves to the global position without a restart

#### Scenario: Manual becomes unavailable after clearing
- **WHEN** the user clears a manual profile override
- **THEN** the manual mode requires placing the panel again and the page does not present stale coordinates as a usable position

#### Scenario: A later mode change creates a new override
- **WHEN** the user selects a placement mode after clearing the override
- **THEN** the choice is saved to the active profile as a new override and applies to the live overlay

#### Scenario: Preview follows the effective source
- **WHEN** the effective position source changes between the profile and global defaults
- **THEN** the Overlay preview and the displayed coordinates reflect the same effective position as the live overlay
