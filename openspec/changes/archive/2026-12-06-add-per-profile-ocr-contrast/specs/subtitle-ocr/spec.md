# Spec Delta

## ADDED Requirements

### Requirement: Optional contrast-normalized OCR input
When the active profile enables OCR contrast enhancement, the system SHALL convert the OCR input frame to grayscale and stretch its contrast before detection. The original captured frame SHALL remain in use for change detection, background-plate classification, and overlay geometry. Recognition results SHALL use the same frame-local coordinates as the original frame.

#### Scenario: Disabled path is unchanged
- **WHEN** the active profile disables OCR contrast enhancement
- **THEN** the captured frame is passed to recognition without contrast preprocessing

#### Scenario: Low-contrast line recovered
- **WHEN** a light subtitle line over a bright patterned background is missed by raw detection but is readable after contrast normalization
- **THEN** enabling OCR contrast enhancement recognizes the line and its text can be translated

#### Scenario: Geometry is preserved
- **WHEN** OCR contrast enhancement is enabled
- **THEN** each recognized block rectangle refers to the same frame coordinates as it would with raw input

#### Scenario: Preprocessing failure falls back
- **WHEN** contrast normalization cannot be applied to a frame
- **THEN** the system uses the raw frame for that recognition pass, reports a warning, and keeps the pipeline running

#### Scenario: Original frame remains authoritative
- **WHEN** OCR contrast enhancement is enabled
- **THEN** change detection, background-plate grouping, and overlay placement use the untouched captured frame
