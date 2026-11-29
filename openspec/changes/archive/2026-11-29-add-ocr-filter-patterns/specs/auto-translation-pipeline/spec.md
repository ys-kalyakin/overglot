# Spec Delta

## ADDED Requirements

### Requirement: Custom recognized-text filtering

The pipeline SHALL apply the active profile's regular-expression filters to each recognized text block before the minimum-length check, dialogue heuristics, line creation, and translation. It SHALL remove every matched fragment and continue processing the remaining text. Multiple patterns SHALL be evaluated independently against the original text, and the union of their matches SHALL be removed.

#### Scenario: Remove a license plate from dialogue

- **WHEN** the active profile contains a pattern for vehicle plates and OCR returns `GET IN THE CAR LC 5241`
- **THEN** the plate fragment is removed and only `GET IN THE CAR` is translated and displayed

#### Scenario: Multiple patterns match one block

- **WHEN** two configured patterns match two different fragments of the same recognized text
- **THEN** both fragments are removed and the remaining text continues through the pipeline

#### Scenario: No pattern matches

- **WHEN** none of the configured patterns match the recognized text
- **THEN** the text continues through the pipeline unchanged

#### Scenario: Filters run before other checks

- **WHEN** a custom pattern removes a fragment and the remaining text falls below the configured minimum length
- **THEN** the existing short-text behavior applies to the remaining text

#### Scenario: Pattern matches Japanese text

- **WHEN** a configured pattern matches a fragment of recognized Japanese text
- **THEN** the fragment is removed and the remaining Japanese text continues through the pipeline

### Requirement: Empty result after custom filtering

When the configured filters remove all recognized characters, the pipeline SHALL treat the recognition as absent source. It SHALL NOT create or modify a dialogue line, request a translation, or reserve an overlay slot, and it SHALL record the filter skip reason.

#### Scenario: Only a plate is recognized

- **WHEN** OCR returns only a vehicle plate that matches a configured pattern
- **THEN** no line is created, no translation is requested, no overlay slot is reserved, and diagnostics report a filter skip

#### Scenario: Filtered text discards a provisional line

- **WHEN** a provisional line is waiting for settlement and the next recognition is emptied by a custom filter
- **THEN** the provisional line is discarded as if OCR had reported no text

#### Scenario: Filtered text starts history linger

- **WHEN** the source disappears and OCR reports only text emptied by a custom filter
- **THEN** history linger starts as if no text were recognized

### Requirement: Custom filter pattern availability

The pipeline SHALL skip an invalid regular expression and continue with the valid patterns and normal recognition. It SHALL apply a changed filter list to subsequent recognitions without restarting the application.

#### Scenario: Invalid expression in a profile

- **WHEN** the active profile contains a pattern that does not compile
- **THEN** the remaining valid patterns still apply and OCR and translation continue

#### Scenario: Filter list changes while running

- **WHEN** the user edits the active profile's filter list while capture is running
- **THEN** subsequent recognitions use the updated list without restarting the application

#### Scenario: Profile switch changes filters

- **WHEN** the active profile changes to one with a different filter list
- **THEN** subsequent recognitions in the new session use that profile's filters

## MODIFIED Requirements

### Requirement: Filtering diagnostics

The pipeline SHALL expose diagnostics for filtering decisions: the number of provisional lines discarded, the number of duplicate lines suppressed, the number of recognized lines ignored for being shorter than the configured minimum, the number of custom filter matches applied, and the number of recognitions emptied by custom filters. It SHALL expose the most recent discard reason so the behavior can be verified and tuned without changing the OCR region.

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

#### Scenario: Custom filter removes a fragment

- **WHEN** a configured pattern removes part of the recognized text and some text remains
- **THEN** the custom-filter match counter increases and the remaining text continues through the pipeline

#### Scenario: Custom filter empties the recognition

- **WHEN** the configured patterns remove all recognized characters
- **THEN** the emptied-recognition counter increases and the skip reason reports custom filtering
