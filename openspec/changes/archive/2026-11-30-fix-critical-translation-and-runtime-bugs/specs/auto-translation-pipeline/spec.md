# Spec Delta

## MODIFIED Requirements

### Requirement: Rendered-line deduplication
The pipeline SHALL split each finished translation into rendered physical lines and drop a line whose whitespace-insensitive identity matches the immediately preceding kept line within that same translation. Remaining lines SHALL keep their original spacing and SHALL be stored and displayed as the translation. A whitespace-only difference SHALL count as the same line identity. The pipeline SHALL NOT drop a rendered line because it matches a translation displayed for a different source line.

#### Scenario: Internal duplicate in the first translation
- **WHEN** no finished translation is visible and the first finished translation contains two identical rendered lines A and A
- **THEN** the translation is stored and displayed as one line A in one row

#### Scenario: Internal duplicate with a different previous line
- **WHEN** translated line B is visible and a new finished translation contains A followed by A
- **THEN** the translation is stored and displayed as one line A

#### Scenario: Spacing variant of the last line
- **WHEN** a finished translation contains `-Нет` followed by `- Нет` as the last line
- **THEN** the spacing variant is dropped as an internal duplicate

#### Scenario: Mixed repeated and new lines
- **WHEN** a new finished translation contains A followed by A and then a different line B
- **THEN** only A and B are stored and displayed for the new line

#### Scenario: Distinct multi-line translation
- **WHEN** a new finished translation contains different rendered lines
- **THEN** all of its lines are preserved

#### Scenario: Repeated translation from a different source
- **WHEN** a new source line translates to the same rendered text as the newest displayed line from a different source
- **THEN** the new translation is stored and displayed in its own row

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
- **WHEN** two adjacent active lines have different source text but their translations render identically
- **THEN** both translated rows are displayed in recognition order, as defined by the subtitle-overlay capability

## ADDED Requirements

### Requirement: Distinct-source identical translations
The pipeline SHALL keep a translated line whose source text differs from another visible line, even when both translations render identically. The new line SHALL receive its own visible slot and panel row. Source-level duplicate and near-duplicate suppression SHALL remain the only mechanisms that merge repeated source text.

#### Scenario: Two dialogue lines share a translation
- **WHEN** two adjacent source lines differ but both translate to `Yes.`
- **THEN** both translated rows are retained in recognition order

## REMOVED Requirements

### Requirement: Repeated displayed translation suppression
**Reason**: It discarded distinct source dialogue lines that legitimately translate to the same rendered text.
**Migration**: No user action is required; identical translations from different sources now remain visible as separate rows.

### Requirement: Suppressed repeat with an existing placeholder
**Reason**: Cross-line translation suppression is removed, so a finished translation no longer removes a displayed placeholder because its text matches another row.
**Migration**: No user action is required; pending placeholders resolve through the normal line lifecycle.

### Requirement: Streamed partial line filtering
**Reason**: Streamed partials are no longer withheld because they match the last displayed translation from a different source. Duplicate physical lines within one translation are still filtered when rendered.
**Migration**: No user action is required; partial text is shown in its own line's slot.

### Requirement: Repeated translation diagnostics
**Reason**: The pipeline no longer suppresses finished translations by comparing rendered text across lines, so the `duplicate-output` counter and skip reason no longer exist.
**Migration**: Use the remaining discard-reason and skip-reason diagnostics; no replacement counter is needed.
