# Spec Delta

## MODIFIED Requirements

### Requirement: Filtering diagnostics
The pipeline SHALL expose diagnostics for filtering decisions: the number of provisional lines discarded, the number of duplicate lines suppressed, and the number of recognized lines ignored for being shorter than the configured minimum. It SHALL expose the most recent discard reason so the behavior can be verified and tuned without changing the OCR region.

#### Scenario: Discarded provisional line
- **WHEN** a provisional line is discarded because OCR reported no text or a different text
- **THEN** the discarded-provisional counter increases and the reason is available in diagnostics

#### Scenario: Suppressed duplicate
- **WHEN** a repeat is suppressed because all later lines are provisional
- **THEN** the duplicate-suppression counter increases and the retained line remains current

#### Scenario: Ignored short text
- **WHEN** recognized text is shorter than the configured minimum
- **THEN** the short-text counter increases and the skip reason reports a short recognition

#### Scenario: Truncated OCR variant
- **WHEN** a shorter OCR variant of the current line is treated as jitter
- **THEN** the jitter decision is observable through the skip reason without allocating a line

## ADDED Requirements

### Requirement: Minimum recognized text length
The pipeline SHALL ignore recognized source text shorter than the configured minimum character count. The default SHALL be 15 characters and a value of 0 SHALL disable the filter. Ignored text SHALL NOT create or modify a dialogue line and SHALL NOT be translated or displayed. The pipeline SHALL treat an ignored short recognition as absent source for history-linger purposes.

#### Scenario: Short OCR garbage
- **WHEN** OCR reports a fragment shorter than the configured minimum
- **THEN** no line is created, no translation request is made, and no overlay slot is reserved

#### Scenario: Typewriter reaches the threshold
- **WHEN** a growing subtitle is shorter than the minimum and later reaches the configured length
- **THEN** a line is created only from the version that meets the threshold

#### Scenario: Existing line is protected
- **WHEN** a valid line is visible and OCR briefly reports only a shorter fragment of it
- **THEN** the visible line keeps its previous source text and the short fragment does not replace it

#### Scenario: Short text is treated as absence
- **WHEN** the source disappears and OCR reports only short noise
- **THEN** history linger starts as if no text were recognized

#### Scenario: Filter disabled
- **WHEN** the minimum is configured as 0
- **THEN** every non-empty recognized text can start or update a line as before

### Requirement: Adjacent OCR variant suppression
When incoming recognized text is a truncated variant of the newest active line, the pipeline SHALL treat it as OCR jitter even when the removed suffix exceeds the normal short-line edit tolerance. It SHALL keep the longer source text, refresh the line, and SHALL NOT allocate a visible slot or translation request. A shorter text that is not a prefix or near-match of the newest line SHALL remain a candidate for a new subtitle.

#### Scenario: OCR drops the suffix
- **WHEN** the current line is `Это длинная строка` and OCR next reports `Это длинная`
- **THEN** the shorter text is treated as jitter and the line is not duplicated

#### Scenario: OCR drops the suffix twice
- **WHEN** the same truncated source is reported over several frames
- **THEN** the line remains one line, is not retranslated, and no second slot appears

#### Scenario: Different shorter line
- **WHEN** the incoming shorter text does not share the current line's prefix
- **THEN** it is treated as a new subtitle candidate

#### Scenario: Translated duplicate rows
- **WHEN** two adjacent active lines would display the same translated text
- **THEN** the overlay keeps only the newest row, as defined by the subtitle-overlay capability
