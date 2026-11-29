# Spec Delta

## MODIFIED Requirements

### Requirement: Coordinate mapping
The system SHALL map capture buffer coordinates to output coordinates so that the overlay can be placed next to, over, or at an arbitrary position on the captured output under fractional scaling and multi-monitor layouts. If the mapping cannot be determined, it SHALL report a calibration error and SHALL NOT draw a misaligned overlay.

#### Scenario: Fractional scaling
- **WHEN** the monitor uses a fractional scale factor
- **THEN** the overlay uses the mapped logical region for its placement and stays aligned with the captured content

#### Scenario: Adjacent placement
- **WHEN** the placement mode is `below` or `above`
- **THEN** the overlay strip is placed adjacent to the captured region without overlapping it

#### Scenario: Overlapping placement
- **WHEN** the placement mode is `overlay` or `manual` and the panel intersects the captured region
- **THEN** the overlay is aligned to the mapped logical region and the OCR stream contains only game content, never the translation text

#### Scenario: Unknown mapping
- **WHEN** the system cannot relate the capture stream geometry to an output
- **THEN** it reports a calibration error, disables the overlay, and keeps capture available for diagnostics
