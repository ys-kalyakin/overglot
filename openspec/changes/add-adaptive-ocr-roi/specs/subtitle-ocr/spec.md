# Spec Delta

## ADDED Requirements

### Requirement: Text-local scan region

OCR SHALL be allowed to scan a vertical region smaller than the captured frame when that region is derived from the last recognized text band and the rows that changed since the previous frame. It SHALL fall back to the full captured frame when no such evidence exists, when the derived region would cover most of the frame, or when the captured scene changed too broadly to isolate text.

#### Scenario: Small text grows into a larger block

- **WHEN** the previous subtitle was one short line and the next frame contains a taller or multi-line subtitle
- **THEN** the scan region includes both the previous band and the changed rows, and the complete new text is recognized

#### Scenario: Text moves to another band

- **WHEN** a subtitle disappears from one band and appears in another
- **THEN** the scan region for that pass includes both the vacated and the new band

#### Scenario: Camera changes most of the frame

- **WHEN** most rows of the captured frame change between samples
- **THEN** OCR scans the full captured frame instead of a narrow region

#### Scenario: First frame or reset

- **WHEN** no previous recognized band or frame comparison exists
- **THEN** OCR scans the full captured frame

#### Scenario: Periodic full-frame rescan

- **WHEN** dialogue remains active while a text band is reused
- **THEN** a full-frame scan occurs at least once per second so text outside the current band is not missed

### Requirement: Scan-region boundary safety

When OCR runs on a bounded region and a recognized block touches that region's boundary, the system SHALL treat the result as potentially clipped and SHALL repeat recognition on the full captured frame before the text reaches the pipeline.

#### Scenario: Text grows downward

- **WHEN** text expands below the previous band and a recognized block touches the bottom boundary of the scan region
- **THEN** recognition is repeated on the full frame and the complete text is used

#### Scenario: Text grows upward

- **WHEN** text expands above the previous band and a recognized block touches the top boundary of the scan region
- **THEN** recognition is repeated on the full frame and the complete text is used

#### Scenario: Full-frame boundary is accepted

- **WHEN** the repeated full-frame pass still produces a block touching the captured frame edge
- **THEN** the result is accepted without another retry

### Requirement: Full-frame block coordinates

Recognized block rectangles SHALL remain in captured-frame coordinates after a cropped recognition pass, so focus-band tracking and in-place overlay placement behave as if the full frame had been scanned.

#### Scenario: In-place card placement

- **WHEN** a cropped OCR pass returns a block
- **THEN** the in-place card uses that block's position in the full captured frame

#### Scenario: Focus band after a cropped pass

- **WHEN** a cropped OCR pass returns text
- **THEN** the next focus band is computed from block rectangles expressed in captured-frame coordinates
