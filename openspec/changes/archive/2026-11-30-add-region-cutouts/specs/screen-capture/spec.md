# Spec Delta

## MODIFIED Requirements

### Requirement: Subtitle region selection

The system SHALL let the user select a non-empty rectangular subtitle region directly on the live game output through the on-screen picker, without requiring an active capture session or portal permission, and SHALL let the user exclude edge-attached rectangular cutouts from that region. It SHALL persist the region and its cutouts relative to the captured monitor so they apply after restart and after the monitor resolution changes.

#### Scenario: First region selection

- **WHEN** the user opens the on-screen picker over the live game and confirms a rectangle and any cutouts
- **THEN** the region and cutouts are saved and used for subsequent frames

#### Scenario: Selection without capture

- **WHEN** the user selects a region before granting capture permission or while capture is stopped
- **THEN** the region is saved and becomes effective when capture starts

#### Scenario: Resolution change

- **WHEN** the selected monitor changes resolution or scale
- **THEN** the saved region and cutouts map proportionally onto the new frame and remain within the monitor bounds

#### Scenario: Invalid region

- **WHEN** the selected rectangle is empty, smaller than the minimum supported size, or outside the output, or a cutout is outside the rectangle or detached from its edges
- **THEN** the system rejects it with an explanatory message and keeps the previous valid region

## ADDED Requirements

### Requirement: Cutout masking

The capture crop SHALL keep the base region's pixel dimensions and SHALL fill every pixel covered by a cutout with transparent black before the frame is delivered to OCR. Pixels outside all cutouts SHALL remain unchanged.

#### Scenario: Cutout pixels masked

- **WHEN** a frame is cropped for a region with a cutout
- **THEN** pixels covered by the cutout are transparent black and the other pixels keep the captured content

#### Scenario: Frame dimensions unchanged

- **WHEN** cutouts are present
- **THEN** the cropped frame keeps the dimensions of the base region

#### Scenario: Multiple cutouts masked

- **WHEN** the region has several cutouts
- **THEN** every covered pixel is masked and no unmasked pixel is altered

#### Scenario: OCR does not process excluded content

- **WHEN** a fixed HUD element lies inside a cutout
- **THEN** OCR receives black pixels for that element instead of its visible content
