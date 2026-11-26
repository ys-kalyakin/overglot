# Spec Delta

## ADDED Requirements

### Requirement: Plausible subtitle characters

Before returning recognized text, OCR SHALL reject a line that contains control, private-use, or replacement characters, that is dominated by symbols or punctuation rather than letters, kana, or ideographs, or that consists of degenerate character repetition. A rejected line SHALL NOT reach translation.

#### Scenario: Background noise

- **WHEN** the subtitle region contains no readable text and OCR produces only implausible character fragments
- **THEN** the OCR result is no text and no translation request is made

#### Scenario: Symbol garbage

- **WHEN** a recognized line consists mostly of arbitrary symbols rather than letters, kana, ideographs, or allowed dialogue punctuation
- **THEN** the line is rejected

#### Scenario: Degenerate repetition

- **WHEN** a recognized line is a long repetition of one or two characters that does not form a credible subtitle
- **THEN** the line is rejected

### Requirement: Language-compatible subtitle text

OCR SHALL apply a language-specific allowed-character set after inferring or reading the source language. A line dominated by scripts unrelated to the active Japanese or English mode SHALL be rejected, while Latin names, numbers, and mixed-script names inside Japanese text SHALL be preserved.

#### Scenario: Mixed-script name

- **WHEN** Japanese subtitle text contains a Latin character name or a number
- **THEN** the name or number is preserved and the line is not rejected for mixing scripts

#### Scenario: Wrong script

- **WHEN** the configured source language is Japanese or English and a line consists predominantly of unrelated scripts with no credible subtitle content
- **THEN** the line is rejected

### Requirement: Preserved valid subtitle content

The plausibility filter SHALL preserve valid short interjections, names, numbers, and recognized dialogue-punctuation patterns used for silence, hesitation, or emphasis, provided they meet the configured confidence and minimum-length criteria.

#### Scenario: Valid short line

- **WHEN** the region contains a short but valid subtitle such as a two-character interjection
- **THEN** the line is preserved and can be translated

#### Scenario: Dialogue punctuation

- **WHEN** a recognized line is a recognized silence, hesitation, or emphasis pattern made only of dialogue punctuation
- **THEN** the line is preserved when it otherwise meets the confidence and length criteria

### Requirement: No text after filtering

When every candidate line in a recognition pass is rejected by the plausibility filter, the pass SHALL return the explicit no-text outcome and SHALL NOT trigger translation.

#### Scenario: Rejected text is not translated

- **WHEN** all recognized lines in a pass are rejected by the plausibility filter
- **THEN** the pass returns no text and no translation is requested

### Requirement: Duplicate recognition suppression

When one recognition pass yields multiple lines with the same normalized text, OCR SHALL return at most one occurrence and SHALL prefer the detection with the highest confidence. When overlapping detection boxes contain near-identical text, OCR SHALL keep the highest-confidence occurrence. Lines with different text SHALL NOT be merged solely because their boxes overlap.

#### Scenario: Duplicate detection boxes

- **WHEN** the same subtitle line is detected twice in one frame with identical normalized text
- **THEN** only one copy is included in the recognized text

#### Scenario: Overlapping near-duplicates

- **WHEN** two overlapping boxes contain nearly identical OCR text
- **THEN** the higher-confidence occurrence is kept and the other is discarded

#### Scenario: Two-line subtitle

- **WHEN** a subtitle occupies two lines with different text
- **THEN** both lines are preserved in reading order

#### Scenario: Overlapping different text

- **WHEN** two overlapping boxes contain clearly different text
- **THEN** both candidates remain available for reading-order assembly rather than one being dropped as a duplicate
