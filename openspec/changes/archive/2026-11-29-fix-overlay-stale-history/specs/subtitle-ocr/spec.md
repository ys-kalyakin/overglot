# Spec Delta

## MODIFIED Requirements

### Requirement: Plausible subtitle characters
Before returning recognized text, OCR SHALL reject a line that contains control, private-use, or replacement characters, that is dominated by symbols or punctuation rather than letters, kana, or ideographs, or that consists of degenerate character repetition. A rejected line SHALL NOT reach translation. A natural long dialogue line SHALL NOT be treated as degenerate repetition merely because it uses a small alphabet.

#### Scenario: Background noise
- **WHEN** the subtitle region contains no readable text and OCR produces only implausible character fragments
- **THEN** the OCR result is no text and no translation request is made

#### Scenario: Symbol garbage
- **WHEN** a recognized line consists mostly of arbitrary symbols rather than letters, kana, ideographs, or allowed dialogue punctuation
- **THEN** the line is rejected

#### Scenario: Degenerate repetition
- **WHEN** a recognized line is a long repetition of one or two characters that does not form a credible subtitle
- **THEN** the line is rejected

#### Scenario: Long natural dialogue
- **WHEN** a long English sentence uses a normal alphabet but only a small set of distinct characters
- **THEN** the line is kept and can be translated instead of being rejected as degenerate repetition
