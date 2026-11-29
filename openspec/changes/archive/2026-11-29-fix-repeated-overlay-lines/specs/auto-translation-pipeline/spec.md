# Spec Delta

## ADDED Requirements

### Requirement: Repeated displayed translation suppression

The pipeline SHALL compare each finished translation with the last displayed rendered line of the newest visible translation. When every rendered line matches that identity, it SHALL keep the existing row, remove the new line, and SHALL NOT allocate another visible slot or panel row. When no visible row has a finished translation, the new line SHALL be displayed normally.

#### Scenario: Cached repeat of the displayed line

- **WHEN** a translated line is visible and the same text is recognized and translated again from the cache
- **THEN** the new line is removed before display, the existing row stays visible, and no second slot is allocated

#### Scenario: Repeat after a pending row

- **WHEN** translated line A is visible, line B is still pending, and a new finished translation also renders as A
- **THEN** the new line is removed, A keeps its row, and B keeps its pending slot

#### Scenario: Multi-line repeat block

- **WHEN** translated line A is visible and a new finished translation contains two identical rendered lines A and A
- **THEN** both lines are dropped, the new line is removed, and A keeps its single row

#### Scenario: Different translation

- **WHEN** a new finished translation differs from the last displayed rendered line
- **THEN** the new line is displayed in its own slot as before

#### Scenario: Repeat after a different finished line

- **WHEN** line A is visible, a different line B becomes visible with its own finished translation, and A is translated again
- **THEN** the second A is displayed because the last displayed rendered line is B

#### Scenario: No finished translation visible

- **WHEN** the visible history contains only pending placeholders and no finished translation
- **THEN** the first finished translation is displayed normally

### Requirement: Rendered-line deduplication

The pipeline SHALL split each finished translation into rendered physical lines and drop a line whose whitespace-insensitive identity matches the preceding kept line or the last displayed rendered line. Remaining lines SHALL keep their original spacing and SHALL be stored and displayed as the translation. A whitespace-only difference SHALL count as the same line identity.

#### Scenario: Internal duplicate in the first translation

- **WHEN** no finished translation is visible and the first finished translation contains two identical rendered lines A and A
- **THEN** the translation is stored and displayed as one line A in one row

#### Scenario: Spacing variant of the last line

- **WHEN** the displayed line is `-Нет` and a new finished translation contains `- Нет`
- **THEN** the spacing variant is dropped as a duplicate of the displayed line

#### Scenario: Mixed repeated and new lines

- **WHEN** translated line A is visible and a new finished translation contains A followed by a different line B
- **THEN** only B is stored and displayed for the new line

#### Scenario: Internal duplicate with a different previous line

- **WHEN** translated line B is visible and a new finished translation contains A followed by A
- **THEN** the translation is stored and displayed as one line A

#### Scenario: Distinct multi-line translation

- **WHEN** a new finished translation contains different rendered lines that do not repeat the displayed line
- **THEN** all of its lines are preserved

### Requirement: Suppressed repeat with an existing placeholder

When a repeated output already occupies a visible pending slot, the pipeline SHALL remove that slot when the finished translation confirms the repeat. The existing translated row and any unrelated pending rows SHALL remain, and no placeholder ghost SHALL remain for the suppressed line.

#### Scenario: Placeholder shown before the duplicate is known

- **WHEN** a new line has been displayed with a placeholder and its finished translation then matches the last displayed rendered line
- **THEN** the placeholder slot is removed and the panel keeps the existing translated row without a duplicate

#### Scenario: Placeholder for an unrelated line stays

- **WHEN** the suppressed repeat's slot is removed while another pending line has its own placeholder
- **THEN** the unrelated placeholder remains in its reserved slot

### Requirement: Streamed partial line filtering

While a translation streams, the pipeline SHALL apply rendered-line deduplication to the partial. It SHALL withhold a partial when no line remains and SHALL render the remaining lines when the stream diverges.

#### Scenario: Duplicate partial withheld

- **WHEN** the first streamed partial equals the newest visible finished translation
- **THEN** the partial is not rendered as a new row

#### Scenario: Duplicate line inside a partial

- **WHEN** a streamed partial contains two identical rendered lines
- **THEN** the partial is rendered with one copy of those lines

#### Scenario: Stream diverges

- **WHEN** a withheld partial later grows into text that differs from the last displayed rendered line
- **THEN** the differing partial is rendered in the pending slot

#### Scenario: Final translation still repeats

- **WHEN** the stream completes with the same text as the newest visible finished translation
- **THEN** the line is removed and no duplicate row appears

### Requirement: Repeated translation diagnostics

The pipeline SHALL expose the number of finished translations suppressed as repeats of the newest visible translation and SHALL expose the most recent discard reason. A suppressed repeat SHALL increment the counter and report a `duplicate-output` skip reason; a translation that is displayed SHALL NOT increment it.

#### Scenario: Suppressed repeat is counted

- **WHEN** a finished translation is suppressed because it repeats the newest visible translation
- **THEN** the duplicate-output counter increases and the skip reason reports `duplicate-output`

#### Scenario: Displayed repeat is not counted

- **WHEN** a finished translation differs from the newest visible translation and is displayed
- **THEN** the duplicate-output counter does not increase
