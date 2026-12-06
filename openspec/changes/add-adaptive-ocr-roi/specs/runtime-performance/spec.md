# Spec Delta

## ADDED Requirements

### Requirement: Adaptive OCR input region

While dialogue is active, the pipeline SHALL reduce the image passed to OCR detection to the text-local region instead of the full captured frame whenever the last text band and the changed rows identify a region smaller than the frame. Reducing the region SHALL NOT change the configured capture rate, OCR thread count, or recognition result contract.

#### Scenario: Stable background during dialogue

- **WHEN** a subtitle changes while most of the captured background stays static
- **THEN** OCR inference runs on a region shorter than the captured frame

#### Scenario: Animated background

- **WHEN** most of the captured frame changes between samples
- **THEN** OCR inference runs on the full captured frame and no narrow region is applied

#### Scenario: No text evidence

- **WHEN** no previous text band exists
- **THEN** OCR inference runs on the full captured frame

### Requirement: OCR region diagnostics

Release-build diagnostics SHALL report how many OCR passes used a cropped region, how many used the full frame, how many were repeated because a block touched the crop boundary, and the region height applied to the most recent pass. The periodic diagnostics log SHALL include these values.

#### Scenario: Cropped pass is counted

- **WHEN** an OCR pass runs on a text-local region
- **THEN** the cropped-pass count increases and the logged region height is smaller than the captured frame height

#### Scenario: Full pass is counted

- **WHEN** an OCR pass runs on the full captured frame
- **THEN** the full-pass count increases and the logged region height equals the captured frame height

#### Scenario: Boundary retry is counted

- **WHEN** a cropped pass is repeated on the full frame because a block touched the crop boundary
- **THEN** the boundary-retry count increases

### Requirement: Adaptive region load evidence

The active-dialogue reference scenario SHALL be measured before and after enabling adaptive OCR regions with the existing measurement script, and both language editions of the performance guide SHALL record the comparison. The OCR fixture corpus SHALL keep the accepted text and block coverage of the pre-change build.

#### Scenario: Before and after CPU

- **WHEN** the active-dialogue reference scenario is measured before and after the change
- **THEN** both measurements include the app, capture child, and total CPU and are recorded in the performance guide

#### Scenario: Recognition recall is preserved

- **WHEN** the OCR fixture corpus runs after the change
- **THEN** accepted text and block coverage match the pre-change results

#### Scenario: Camera motion does not regress

- **WHEN** the scene changes across most of the frame
- **THEN** the full-frame fallback keeps the pre-change OCR behavior and does not add a second inference pass
