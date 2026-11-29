# Spec Delta

## MODIFIED Requirements

### Requirement: Stale translation policy
The pipeline SHALL keep the current and previous translations in a dialogue history and SHALL NOT hide the previous translation when new source text is recognized. When a source line is recognized but not yet translated, the pipeline SHALL reserve its slot and keep previous lines visible. When source text disappears, the pipeline SHALL keep the panel for the configured history linger time, but SHALL NOT hide pending lines before their translations are displayed. A visible pending line SHALL keep the panel visible until its translation is displayed or its failure marker replaces the placeholder, and linger expiry SHALL NOT clear it.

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

#### Scenario: Placeholder-only panel is held
- **WHEN** the visible history contains a pending line and OCR reports no text
- **THEN** the panel stays visible with its placeholder after the linger time and the line is not cleared

#### Scenario: Pending line failure resolves the placeholder
- **WHEN** translation fails for a visible pending line
- **THEN** the failure marker replaces the placeholder in the same slot and the panel follows the normal history and linger rules

### Requirement: Reserved source lines and display queue
Every stable recognized source line SHALL receive a display slot at recognition time and SHALL be retained until it has been displayed for the required time or the panel is hidden. Lines that cannot enter the visible history yet SHALL be queued in recognition order. The pending queue SHALL be bounded; on overflow the system SHALL report an overflow and SHALL drop the oldest not-yet-displayed line, recording the drop in diagnostics, rather than dropping lines silently. When a line enters the visible history it SHALL be marked as displayed and SHALL remain the only owner of its slot until eviction, pause, or a session reset. A displayed line SHALL NOT be re-enqueued or re-added by duplicate or growth handling, and removing a line SHALL remove its visible slot as well as its queued entry.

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

#### Scenario: Evicted line does not return
- **WHEN** a line has left the visible history and a later tick or queue drain runs
- **THEN** the evicted line is not re-enqueued or re-shown, and only the current history remains in the panel

#### Scenario: Displayed line is never duplicated
- **WHEN** a line has already entered the visible history and later panels are built
- **THEN** that line identity appears in only one slot and is not duplicated by a queue drain, duplicate refresh, or growth update

#### Scenario: Pending placeholder resolves in place
- **WHEN** a visible pending line receives its translation
- **THEN** the translation replaces the placeholder in the same slot without removing and re-adding the line

#### Scenario: Removing a line frees its slot
- **WHEN** a visible line is evicted or a queued line is dropped
- **THEN** its identity no longer occupies visible history capacity and cannot block later queue draining

## ADDED Requirements

### Requirement: Whitespace-insensitive OCR line identity

When OCR re-reports the same visible characters with different word spacing, the pipeline SHALL treat the variant as the same dialogue line. It SHALL NOT allocate another visible slot or start another translation request for that variant.

#### Scenario: OCR joins or splits words

- **WHEN** OCR first reports `Collectsixhookers...` and then reports `Collectsix hookers...` or `Collect six hookers...`
- **THEN** the pipeline keeps one dialogue line, one slot, and the existing translation request

#### Scenario: Spacing variant is not a new history occurrence

- **WHEN** a spacing-only variant arrives after the line is already displayed
- **THEN** the line is refreshed in place and does not appear twice in the panel
