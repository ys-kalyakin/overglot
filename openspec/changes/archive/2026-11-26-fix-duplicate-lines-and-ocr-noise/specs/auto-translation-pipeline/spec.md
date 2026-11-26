# Spec Delta

## ADDED Requirements

### Requirement: Provisional line confirmation

A newly recognized text SHALL remain provisional until the configured settle time expires. If OCR reports no text or a different text before that confirmation, the provisional line SHALL be discarded without translation, display, or allocation of a visible slot. A line that was already confirmed once SHALL remain confirmed if it grows later, and SHALL NOT be discarded merely because the source subsequently becomes empty.

#### Scenario: Transient false positive

- **WHEN** OCR reports a line once and reports no text before the settle time expires
- **THEN** the line is discarded and no translation request is made

#### Scenario: Confirmed subtitle

- **WHEN** recognized text remains the newest text for the full settle time
- **THEN** it is confirmed, receives its display slot, and is translated once

#### Scenario: Replaced before confirmation

- **WHEN** OCR reports one text and then a different text before the first one settles
- **THEN** the first provisional line is discarded and only the later text can be confirmed

#### Scenario: Typewriter before confirmation

- **WHEN** a provisional line grows into a longer version of itself before confirmation
- **THEN** it remains one provisional line with a refreshed settle deadline and is translated once when complete

#### Scenario: Confirmed line grows then disappears

- **WHEN** a line has already been confirmed and later grows and then OCR reports no text
- **THEN** the confirmed line remains subject to the existing history and linger behavior and is not discarded as provisional

### Requirement: Recent duplicate suppression

When recognized text exactly matches an older active line and every line recognized after that matching line is still provisional, the pipeline SHALL treat the repeat as an OCR duplicate. It SHALL discard the intervening provisional lines, keep the earlier line, and SHALL NOT allocate a new visible slot or translation request. When a confirmed different line exists after the matching line, the repeat SHALL be treated as a new occurrence.

#### Scenario: Flicker between two lines

- **WHEN** a confirmed line A is followed by a provisional line B and then A is recognized again before B is confirmed
- **THEN** B is discarded, A remains the current line, and A is not duplicated in the panel

#### Scenario: Repeated line after a confirmed line

- **WHEN** a line A is followed by a confirmed different line B and then A is recognized again
- **THEN** the repeat is treated as a new subtitle and may receive a new slot

#### Scenario: Repeated current line

- **WHEN** the newest recognized text is identical to the newest active line
- **THEN** the existing line is refreshed without a new slot or translation request

#### Scenario: Different text

- **WHEN** the incoming text matches no active line and is not a growth or jitter variant of the newest line
- **THEN** it becomes a provisional new line as usual

### Requirement: Filtering diagnostics

The pipeline SHALL expose diagnostics for filtering decisions: the number of provisional lines discarded and the number of duplicate lines suppressed. It SHALL expose the most recent discard reason so the behavior can be verified and tuned without changing the OCR region.

#### Scenario: Discarded provisional line

- **WHEN** a provisional line is discarded because OCR reported no text or a different text
- **THEN** the discarded-provisional counter increases and the reason is available in diagnostics

#### Scenario: Suppressed duplicate

- **WHEN** a repeat is suppressed because all later lines are provisional
- **THEN** the duplicate-suppression counter increases and the retained line remains current
