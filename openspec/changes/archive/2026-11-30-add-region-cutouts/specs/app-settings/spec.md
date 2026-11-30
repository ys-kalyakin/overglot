# Spec Delta

## ADDED Requirements

### Requirement: Cutout summary on the Capture page

The Capture page SHALL show how many cutouts are excluded from the saved subtitle region and SHALL explain that Shift+drag adds a cutout in the fullscreen picker. The summary SHALL update after the picker closes. Settings SHALL NOT provide individual cutout editing or removal.

#### Scenario: Saved cutouts are shown

- **WHEN** the saved region has cutouts
- **THEN** the Capture page shows the number of excluded pieces next to the saved region

#### Scenario: No cutouts

- **WHEN** the saved region has no cutouts
- **THEN** the Capture page shows no excluded-piece count

#### Scenario: Picker adds cutouts

- **WHEN** the user confirms a region with cutouts from settings
- **THEN** the Capture page shows the new count without reopening settings

#### Scenario: Picker cancellation keeps the count

- **WHEN** the user cancels the picker
- **THEN** the Capture page keeps the previously saved cutout count

#### Scenario: Picker guidance

- **WHEN** the user reads the Capture page help for the region picker
- **THEN** it explains Shift+drag as the way to exclude a piece from the region

#### Scenario: No individual removal

- **WHEN** the saved region has cutouts
- **THEN** settings offers no control to delete a single cutout; redrawing the base region clears them
