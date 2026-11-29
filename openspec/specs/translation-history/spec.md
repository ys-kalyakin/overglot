# translation-history Specification

## Purpose

Keeps a bounded in-memory record of recent translated dialogue and provides an
in-game reader for reviewing lines that have scrolled out of the overlay.

## Requirements

### Requirement: Bounded in-memory history

The system SHALL retain a fixed-capacity, in-memory history of recent dialogue
lines that entered the visible overlay and SHALL evict the oldest record when
the capacity is reached. History SHALL NOT be written to disk or to logs.

#### Scenario: Capacity eviction
- **WHEN** a new line enters history after the capacity is reached
- **THEN** the newest line is retained and the oldest line is removed

### Requirement: History record content

Each record SHALL contain the recognized source text and either the finished
translation or a failure marker. A line recorded before its translation
finishes SHALL show the source with an in-progress marker until the translation
or failure replaces it.

#### Scenario: Finished translation
- **WHEN** a recorded line receives a finished translation
- **THEN** the record contains both the source text and the translation

#### Scenario: Failed translation
- **WHEN** the translation of a recorded line fails
- **THEN** the record keeps the source text and carries a failure marker

#### Scenario: Translation still in progress
- **WHEN** the reader displays a record whose translation has not finished
- **THEN** the record shows the source text with an in-progress marker, and the marker is replaced when the result arrives

### Requirement: Recording displayed dialogue

A dialogue line SHALL be recorded when it enters the visible overlay history.
Its record SHALL be updated when its translation completes or fails, including
a result that arrives after the line has left the visible overlay while the
record is still retained. Lines that never enter the visible overlay history
SHALL NOT be recorded.

#### Scenario: Displayed line
- **WHEN** a recognized line enters the visible overlay history
- **THEN** it becomes the newest history record

#### Scenario: Late translation
- **WHEN** a translation arrives after its line left the visible overlay but while its record is still retained
- **THEN** the retained record receives the translation

#### Scenario: Filtered or duplicate line
- **WHEN** a recognized line is filtered, suppressed as a duplicate, or dropped before entering the visible overlay history
- **THEN** no history record is created for it

### Requirement: History retention

History SHALL survive pause and resume and settings changes that reset the
dialogue session. It SHALL be cleared when the active game profile changes and
when the application exits.

#### Scenario: Pause and resume
- **WHEN** the user pauses and later resumes the pipeline
- **THEN** the history records retained before the pause are still available

#### Scenario: Settings change
- **WHEN** a settings change resets the dialogue session
- **THEN** the history records are still available

#### Scenario: Profile switch
- **WHEN** the active game profile changes
- **THEN** the history is cleared before records from the new profile are added

#### Scenario: Application exit
- **WHEN** the application exits and later starts again
- **THEN** the history is empty

### Requirement: History reader presentation

The system SHALL provide a fullscreen reader on the game output that shows
retained records in chronological order with the newest entry at the bottom.
The translation SHALL be primary text and the source SHALL be secondary text.
Failed records SHALL carry a visible marker. With no records, the reader SHALL
show an empty state. It SHALL open scrolled to the newest entry.

#### Scenario: Reader over a fullscreen game
- **WHEN** the user opens the reader while a fullscreen game is active
- **THEN** the reader is visible above the game on the game monitor

#### Scenario: Translation and source
- **WHEN** a record has a finished translation
- **THEN** the reader shows the translation as primary text and the source as secondary text

#### Scenario: Failure marker
- **WHEN** a record has no translation because it failed
- **THEN** the reader shows the source and a visible failure marker

#### Scenario: Empty history
- **WHEN** the user opens the reader with no retained records
- **THEN** the reader opens with an empty state and a close hint

#### Scenario: Opens at the newest entry
- **WHEN** the reader opens with more records than fit on one page
- **THEN** the newest entry is visible without further scrolling

### Requirement: Reader navigation

The reader SHALL move one entry with Up/Down, one page with PgUp/PgDn, and jump
to the oldest or newest entry with Home/End. It SHALL scroll with the pointer
wheel. Esc, Enter, or a right-click SHALL close it and return input to the game.

#### Scenario: One entry at a time
- **WHEN** the user presses Up or Down
- **THEN** the visible window moves by one entry

#### Scenario: Pages and ends
- **WHEN** the user presses PgUp, PgDn, Home, or End
- **THEN** the read view moves by one page, to the oldest entry, or to the newest entry respectively

#### Scenario: Pointer wheel
- **WHEN** the user scrolls the pointer wheel over the reader
- **THEN** the reader scrolls through the retained entries

#### Scenario: Closing
- **WHEN** the user presses Esc or Enter, or right-clicks in the reader
- **THEN** the reader closes and the game receives input again

### Requirement: Reader entry points

The reader SHALL be openable from the tray and by an `overglot history` command.
With a running instance, the command SHALL be forwarded to that instance over
the control channel. A second open request SHALL close the open reader.

#### Scenario: Tray
- **WHEN** the user chooses the history action from the tray
- **THEN** the reader opens on the game monitor

#### Scenario: Command with a running instance
- **WHEN** `overglot history` runs while an instance is active
- **THEN** the command is forwarded over the control channel and that instance opens the reader

#### Scenario: Command without a running instance
- **WHEN** `overglot history` runs with no active instance
- **THEN** the command exits with an error stating that Overglot is not running

#### Scenario: Second request closes
- **WHEN** the reader is open and another tray request or `overglot history` arrives
- **THEN** the reader closes

### Requirement: One fullscreen session at a time

The reader SHALL NOT open while the region picker or the overlay positioning
session is active, and those sessions SHALL NOT open while the reader is
active. A refused request SHALL report the conflict without closing the active
session.

#### Scenario: Reader refused during another session
- **WHEN** the user requests the reader while the region picker or the overlay positioning session is active
- **THEN** the reader does not open and the conflict is reported

#### Scenario: Another session refused during the reader
- **WHEN** the user requests the region picker or the overlay positioning session while the reader is open
- **THEN** that session does not open and the conflict is reported

### Requirement: Reader pauses recognition

While the reader is open, the system SHALL pause OCR frame forwarding and SHALL
restore the forwarding behavior that was in effect before it opened when the
reader closes. Translation requests already in flight SHALL be allowed to
complete and update retained records.

#### Scenario: Forwarding is paused
- **WHEN** the reader is open
- **THEN** captured frames are not forwarded for OCR

#### Scenario: In-flight translation updates
- **WHEN** a translation started before the reader opened completes while the reader is open
- **THEN** its retained record is updated

#### Scenario: Close restores forwarding
- **WHEN** the reader closes while the pipeline is not paused
- **THEN** frame forwarding resumes at the normal cadence

### Requirement: Reader failure handling

If the reader cannot resolve the game output or create its surface, the system
SHALL report an actionable error, leave the current overlay state unchanged,
and continue processing frames.

#### Scenario: Surface unavailable
- **WHEN** the layer-shell surface cannot be created
- **THEN** the reader does not open, an actionable error is reported, and the overlay and pipeline keep running normally

#### Scenario: Game output unavailable
- **WHEN** the game output cannot be resolved
- **THEN** the reader does not open and the error names the missing output
