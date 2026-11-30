# Spec Delta

## MODIFIED Requirements

### Requirement: KWin capture exclusion for overlay surfaces
On KWin Wayland the system SHALL mark the overlay's layer-shell windows as excluded from ScreenCast before showing a panel that can cover the OCR region, using KWin's `excludeFromCapture` property. It SHALL keep the integration active only while overlap is needed and SHALL remove it when the application exits or returns to adjacent placement. A confirmation SHALL be valid only when it is newer than the mark recorded before the surface was created; a report from an earlier surface SHALL NOT satisfy the gate. When the capability is unavailable, the system SHALL report it and SHALL NOT allow placement that covers the OCR region.

#### Scenario: Supported KWin session
- **WHEN** the session provides KWin scripting and the `excludeFromCapture` property
- **THEN** every overlay window is marked as excluded before an overlapping panel is shown and capture frames contain no translation text

#### Scenario: Overlay window created later
- **WHEN** the overlay surface is recreated while an overlapping position is active
- **THEN** the new window is marked as excluded and verified before it is shown

#### Scenario: Stale report from an earlier surface
- **WHEN** KWin has already reported an excluded overlay for a previous surface and a new surface is created
- **THEN** the earlier report does not release the new surface, and the overlay waits for a newer excluded report or reports that exclusion was not confirmed

#### Scenario: No newer confirmation before the deadline
- **WHEN** no excluded report newer than the recorded mark arrives before the wait deadline
- **THEN** the overlapping panel is not released, the failure is reported, and capture is not resumed over the visible panel

#### Scenario: Leaving overlapping placement
- **WHEN** the active profile returns to `below` or `above`
- **THEN** the overlay is destroyed, the KWin integration is unloaded, and the adjacent panel remains visible to other screencasts

#### Scenario: Positioning session ends
- **WHEN** the positioning session closes
- **THEN** the integration is unloaded unless the saved position still needs an overlapping panel

#### Scenario: Unsupported compositor
- **WHEN** the session is not KWin or the compositor lacks the exclusion capability
- **THEN** the system reports that overlapping placement is unavailable, keeps `below` and `above` working, and does not show a panel over the OCR region

#### Scenario: KWin scripting fails
- **WHEN** the exclusion script cannot be loaded or the property cannot be set
- **THEN** the system reports the failure, does not show an overlapping panel, and leaves the saved position unchanged

#### Scenario: Exclusion is lost while running
- **WHEN** the excluded property disappears while an overlapping panel is visible
- **THEN** the system hides the overlapping panel before the next OCR sample and reports the failure

#### Scenario: Cleanup on exit
- **WHEN** the application exits
- **THEN** the KWin integration is unloaded and no exclusion state or script remains

#### Scenario: Diagnostics report the capability
- **WHEN** the application reports its desktop capabilities
- **THEN** it states whether capture exclusion for the overlay is available
