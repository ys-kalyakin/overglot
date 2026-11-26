# Spec Delta

## MODIFIED Requirements

### Requirement: Duplicate suppression
The pipeline SHALL treat a different text as OCR jitter only when the difference is limited to a small number of characters relative to the line length and the text is not longer than the current line. It SHALL treat a longer text that preserves most of the current line as growth, even when OCR noise changes part of the prefix. A suppressed update SHALL NOT freeze the slot's source text against later genuine changes.

#### Scenario: Repeated line
- **WHEN** a previously translated subtitle with the same normalized text reappears under the same context
- **THEN** the cached translation is shown without a new request

#### Scenario: Short but different line
- **WHEN** OCR recognizes a short line that differs from the current line by a meaningful character change
- **THEN** it is treated as a new subtitle, receives a new slot, and is translated

#### Scenario: OCR jitter
- **WHEN** OCR output for the same long line differs only by one or two noisy characters and is not longer
- **THEN** it is treated as the same subtitle and is not retranslated

#### Scenario: Genuine change
- **WHEN** the text differs beyond the length-aware jitter tolerance
- **THEN** it is treated as a new subtitle and is translated

#### Scenario: Noisy typewriter growth
- **WHEN** a growing line adds new text but OCR noise changes part of the already recognized prefix
- **THEN** it is treated as growth, the slot's source text is updated, and the completed line is translated once

### Requirement: Stale translation policy
The pipeline SHALL keep the current and previous translations in a dialogue history and SHALL NOT hide the previous translation when new source text is recognized. When a source line is recognized but not yet translated, the pipeline SHALL reserve its slot and keep previous lines visible. When source text disappears, the pipeline SHALL keep the panel for the configured history linger time, but SHALL NOT hide pending lines before their translations are displayed.

#### Scenario: New line replaces old
- **WHEN** a new subtitle is recognized while an older translation is displayed
- **THEN** the older translation moves to a previous slot, the new line's slot is reserved, and the panel remains visible

#### Scenario: Subtitle cleared
- **WHEN** OCR reports no text
- **THEN** the last translations remain visible for the configured history linger time and then disappear if no pending line remains

#### Scenario: Linger disabled
- **WHEN** the history linger time is configured to zero
- **THEN** the panel is hidden as soon as no current or pending line remains

#### Scenario: Late translation after the source cleared
- **WHEN** a translation arrives after its source line has disappeared but before the pending line is dropped
- **THEN** it is displayed in its reserved slot before the panel hides

### Requirement: Recovery and diagnostics
The pipeline SHALL survive OCR, translation, or overlay errors without exiting, SHALL report the failing stage, and SHALL continue processing later frames. It SHALL expose diagnostics including frame timing, OCR duration, translation duration, skip reasons, recognized, translated, and displayed line counts, pending display queue depth, and display drops.

#### Scenario: OCR failure
- **WHEN** a recognition run fails
- **THEN** the error is reported and later frames are still processed

#### Scenario: Translation failure
- **WHEN** a translation request fails
- **THEN** the failure is shown in that line's slot, later lines are still translated and displayed, and the application remains responsive

#### Scenario: Diagnostics
- **WHEN** diagnostics are enabled
- **THEN** each pipeline step records why a frame was skipped or processed, how long each stage took, and how many lines are pending or were dropped

#### Scenario: Display backlog
- **WHEN** OCR recognizes lines faster than translations complete
- **THEN** the diagnostics show a growing pending display queue without silently dropping recognized lines

## ADDED Requirements

### Requirement: Dialogue advance mode
The system SHALL use an explicitly configured advance mode for every game session, `manual` or `auto`, and SHALL NOT infer or change the mode automatically. Manual mode SHALL NOT auto-scroll the dialogue history or force a minimum display time. Auto mode SHALL advance the history with the recognized source lines, enforce a minimum visible time per translation, and queue lines when translation is slower than recognition.

#### Scenario: Manual game
- **WHEN** the configured mode is `manual` and the source line has not changed
- **THEN** the current translation or its placeholder remains displayed without a forced timeout and the history does not auto-scroll

#### Scenario: Manual advance
- **WHEN** the configured mode is `manual` and a new source line appears after the player advances
- **THEN** the previous line moves to a history slot and the new line takes the current slot

#### Scenario: Auto game
- **WHEN** the configured mode is `auto` and new source lines appear on a fixed cadence
- **THEN** the history follows the source lines, each translation remains visible for at least the configured minimum time, and lines that are not ready wait in a queue

#### Scenario: Mode is explicit
- **WHEN** OCR timing suggests a different pace than the configured mode
- **THEN** the pipeline keeps the configured mode and does not switch automatically

#### Scenario: Mode change
- **WHEN** the user changes the advance mode
- **THEN** the new mode applies to subsequent lines and survives a restart

### Requirement: Reserved source lines and display queue
Every stable recognized source line SHALL receive a display slot at recognition time and SHALL be retained until it has been displayed for the required time or the panel is hidden. Lines that cannot enter the visible history yet SHALL be queued in recognition order. The pending queue SHALL be bounded; on overflow the system SHALL report an overflow and SHALL drop the oldest not-yet-displayed line, recording the drop in diagnostics, rather than dropping lines silently.

#### Scenario: Translation slower than OCR
- **WHEN** OCR recognizes several lines before their translations complete
- **THEN** the lines are queued in recognition order and each is displayed in turn

#### Scenario: Source disappears before translation
- **WHEN** a line disappears from the capture region before its translation arrives
- **THEN** the line remains in the display queue and its translation is still displayed when it arrives

#### Scenario: Minimum visible time
- **WHEN** a new translation is ready while the current translation has been visible for less than the configured minimum
- **THEN** the new line waits in the queue and the current translation remains visible

#### Scenario: Queue overflow
- **WHEN** the pending display queue reaches its configured bound
- **THEN** the system reports an overflow, drops the oldest not-yet-displayed line, and increments the display-drop diagnostic

#### Scenario: Pause clears the queue
- **WHEN** the user pauses translation
- **THEN** pending display lines are cleared and the panel is hidden

### Requirement: Parallel translation scheduling
The pipeline SHALL issue translation requests for queued lines concurrently up to a configured limit and SHALL tag each request with the line's recognition sequence. It SHALL accept results in any order and assign each result to its line's reserved slot. A request SHALL NOT be cancelled solely because a different line became current; it SHALL be cancelled only when its own source text grows, or on pause, shutdown, or configuration reset.

#### Scenario: OCR outpaces translation
- **WHEN** OCR recognizes a new stable line while previous translation requests are still in flight and the concurrency limit is not reached
- **THEN** the new line's translation starts without waiting for the previous requests to finish

#### Scenario: Out-of-order completion
- **WHEN** a later line's translation completes before an earlier line's translation
- **THEN** each result fills its own reserved slot and the display order remains the recognition order

#### Scenario: Line change does not cancel
- **WHEN** line A is being translated and line B becomes the current source line
- **THEN** line A's request continues, its result is cached, and it is displayed in line A's slot

#### Scenario: Same-line growth cancels
- **WHEN** the source text of a line that is being translated grows
- **THEN** that line's obsolete request is cancelled or disregarded and the completed text is translated once

#### Scenario: Concurrency limit reached
- **WHEN** the configured number of requests is already in flight
- **THEN** additional lines wait in the queue and start as request slots become free

#### Scenario: Pause cancels all requests
- **WHEN** the user pauses translation
- **THEN** all in-flight requests are cancelled and their results are not displayed
