# Spec Delta

## MODIFIED Requirements

### Requirement: Reading-order assembly and normalization
The system SHALL assemble recognized boxes into reading order as one subtitle block that preserves physical line boundaries. Each physical line SHALL be normalized for width forms and whitespace separately, sentence punctuation SHALL be preserved, and the block SHALL be deterministic for the same input frame. Distinct lines SHALL be ordered top to bottom and left to right and SHALL retain the separators that identify them.

#### Scenario: Two-line subtitle
- **WHEN** a subtitle occupies two lines in the region
- **THEN** both lines are returned in top-to-bottom reading order as two logical lines of one subtitle block

#### Scenario: Full-width characters
- **WHEN** the recognized text contains full-width Latin letters or digits
- **THEN** each normalized line uses half-width forms suitable for translation and the line boundaries remain unchanged

#### Scenario: Single-line subtitle
- **WHEN** the region contains one physical subtitle line
- **THEN** the returned block contains no artificial line break

## ADDED Requirements

### Requirement: Physical line preservation
OCR SHALL preserve the physical line boundaries of each recognized subtitle block. The normalized text SHALL contain every detected line separately in reading order and SHALL NOT concatenate distinct lines into a run-on string. The result SHALL expose enough structure for downstream code to recover the line count without re-detecting text.

#### Scenario: Separator between physical lines
- **WHEN** one detection pass returns two different lines
- **THEN** the returned normalized text contains a line separator between them and not only a space

#### Scenario: Duplicate line within a block
- **WHEN** one detection pass returns two identical physical lines
- **THEN** duplicate suppression keeps one occurrence and the block remains one logical line

#### Scenario: Different lines are not merged by duplicate suppression
- **WHEN** one detection pass returns two different lines with overlapping boxes
- **THEN** both lines remain in the block in reading order
