# Spec Delta

## MODIFIED Requirements

### Requirement: Settling and typewriter handling
Before translating new text, the pipeline SHALL wait until the text has been stable for the configured settle time, defaulting to 0.5 seconds. A settle time of 0 SHALL disable the wait and confirm the line on the next pipeline tick. If the text is still growing as in a typewriter reveal, it SHALL wait until the sentence ends or the configured growth settle time passes; a growth settle time of 0 SHALL disable that wait.

#### Scenario: Instant subtitle
- **WHEN** a complete subtitle appears at once and the settle time is the default
- **THEN** it is translated after it has been stable for the settle time

#### Scenario: Instant text with settle disabled
- **WHEN** the settle time is 0 and a complete subtitle appears at once
- **THEN** the line is confirmed on the next pipeline tick and translation starts without a settle wait

#### Scenario: Typewriter reveal
- **WHEN** the text changes from a partial line to a longer version of the same line
- **THEN** the pipeline waits and translates the completed line once instead of translating each prefix

#### Scenario: Mid-sentence pause
- **WHEN** typing pauses on a comma or ellipsis without ending the sentence
- **THEN** the pipeline waits the growth settle time before translating

#### Scenario: Growth wait disabled
- **WHEN** the growth settle time is 0 and a line grows
- **THEN** the line is confirmed on the next tick without an additional growth wait

### Requirement: Provisional line confirmation
A newly recognized text SHALL remain provisional until the configured settle time expires. When the settle time is 0, the line SHALL be confirmed on the next pipeline tick. If OCR reports no text or a different text before that confirmation, the provisional line SHALL be discarded without translation, display, or allocation of a visible slot. A line that was already confirmed once SHALL remain confirmed if it grows later, and SHALL NOT be discarded merely because the source subsequently becomes empty.

#### Scenario: Transient false positive
- **WHEN** OCR reports a line once and reports no text before the settle time expires
- **THEN** the line is discarded and no translation request is made

#### Scenario: Confirmed subtitle
- **WHEN** recognized text remains the newest text for the full settle time
- **THEN** it is confirmed, receives its display slot, and is translated once

#### Scenario: Zero settle confirmation
- **WHEN** the settle time is 0 and OCR reports a line
- **THEN** the line is confirmed on the next pipeline tick

#### Scenario: Replaced before confirmation
- **WHEN** OCR reports one text and then a different text before the first one settles
- **THEN** the first provisional line is discarded and only the later text can be confirmed

#### Scenario: Typewriter before confirmation
- **WHEN** a provisional line grows into a longer version of itself before confirmation
- **THEN** it remains one provisional line with a refreshed settle deadline and is translated once when complete

#### Scenario: Confirmed line grows then disappears
- **WHEN** a line has already been confirmed and later grows and then OCR reports no text
- **THEN** the confirmed line remains subject to the existing history and linger behavior and is not discarded as provisional

### Requirement: Recovery and diagnostics
The pipeline SHALL survive OCR, translation, or overlay errors without exiting, SHALL report the failing stage, and SHALL continue processing later frames. It SHALL expose diagnostics including frame timing, OCR duration, translation duration, time to first streamed token, stream completion duration, partial update count, stream failure count, skip reasons, recognized, translated, and displayed line counts, pending display queue depth, and display drops.

#### Scenario: OCR failure
- **WHEN** a recognition run fails
- **THEN** the error is reported and later frames are still processed

#### Scenario: Translation failure
- **WHEN** a translation request fails
- **THEN** the failure is shown in that line's slot, later lines are still translated and displayed, and the application remains responsive

#### Scenario: Diagnostics
- **WHEN** diagnostics are enabled
- **THEN** each pipeline step records why a frame was skipped or processed, how long each stage took, and how many lines are pending or were dropped

#### Scenario: Streaming diagnostics
- **WHEN** a streamed translation runs
- **THEN** diagnostics record its time to first token, completion duration, partial updates, and any stream failure

#### Scenario: Display backlog
- **WHEN** OCR recognizes lines faster than translations complete
- **THEN** the diagnostics show a growing pending display queue without silently dropping recognized lines

## ADDED Requirements

### Requirement: Streamed partial translation display
While a translation is streaming, the pipeline SHALL display partial translated text in the line's reserved slot without marking the line ready. The final cleaned translation SHALL replace the partial text. Partial text SHALL NOT satisfy the line's ready state, minimum visible time, or cache eligibility. If the stream fails, the line SHALL follow the translation failure policy and SHALL NOT be marked ready.

#### Scenario: Partial text appears
- **WHEN** the first streamed content arrives for a visible pending line
- **THEN** the slot shows the partial text while the line remains pending

#### Scenario: Final text replaces partial
- **WHEN** the stream completes
- **THEN** the cleaned final translation replaces the partial text and the line becomes ready

#### Scenario: Partial does not count as ready
- **WHEN** a slot shows partial text but the stream has not completed
- **THEN** the line does not satisfy minimum-visible-time or queue-advance conditions as a ready translation

#### Scenario: Stream failure keeps the panel stable
- **WHEN** a stream fails after showing partial text
- **THEN** the failure is reported for that line, the line is not marked ready, and other visible lines remain

#### Scenario: Line growth discards partial text
- **WHEN** the source text of a streaming line grows
- **THEN** the partial text for the obsolete revision is discarded and the new revision is translated

#### Scenario: Streaming disabled
- **WHEN** streaming is disabled
- **THEN** the slot keeps its placeholder until the final translation arrives
