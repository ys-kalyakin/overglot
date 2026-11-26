# Spec Delta

## MODIFIED Requirements

### Requirement: Non-overlapping placement
The overlay SHALL be placed outside the captured subtitle region using the dialogue panel's fixed dimensions. The system SHALL validate placement and SHALL NOT display the overlay over any part of the OCR region. The placement SHALL be computed from the configured side and the fixed panel size, and SHALL remain stable while line content changes. When the preferred side does not fit, the system SHALL choose the other side or report a configuration error.

#### Scenario: Preferred placement fits
- **WHEN** the configured overlay position does not intersect the OCR region
- **THEN** the overlay is shown at that position

#### Scenario: Preferred placement intersects
- **WHEN** the configured overlay position would cover part of the OCR region
- **THEN** the system moves it to the nearest non-overlapping position and preserves the setting's intent

#### Scenario: Content changes do not move the panel
- **WHEN** the panel content changes from a short line to a long wrapped line while the style and region are unchanged
- **THEN** the panel keeps the same placement computed from its fixed dimensions

#### Scenario: No valid placement
- **WHEN** no non-overlapping position fits on the output
- **THEN** the system reports a placement error and hides the overlay instead of covering the region

#### Scenario: No capture feedback
- **WHEN** the overlay is visible and frames are captured for OCR
- **THEN** the captured region contains only game content and never the translation text

### Requirement: Persistent appearance settings
The system SHALL persist the overlay anchor, offset, fixed panel width, history slot count, per-slot line capacity, font size, text color, background opacity, previous-line dimming, placeholder mode, and padding. Changes SHALL apply without restarting the application and SHALL place the overlay on the same output as the capture.

#### Scenario: Live style change
- **WHEN** the user changes the overlay font size or background opacity
- **THEN** the visible overlay updates immediately and the setting survives a restart

#### Scenario: Live history change
- **WHEN** the user changes the number of history slots or the previous-line dimming
- **THEN** the visible panel updates immediately without changing its anchor or surface position

#### Scenario: Second monitor
- **WHEN** capture is configured on a non-primary monitor
- **THEN** the overlay appears on that monitor next to the captured region

### Requirement: Translation text rendering
The overlay SHALL render Cyrillic and Latin text with correct shaping, wrap long translations within a slot up to a configurable per-slot line limit, preserve intentional line breaks, and remain legible against game content through a configurable background. When a translation exceeds its slot's line limit, the system SHALL shrink the text or truncate it with an ellipsis without changing the panel size. When no current, previous, or pending line exists, the panel SHALL be hidden rather than showing an empty box.

#### Scenario: Long translation
- **WHEN** a translated line is wider than the configured slot
- **THEN** it wraps onto additional lines within the slot and remains within the monitor bounds

#### Scenario: Translation exceeds the slot
- **WHEN** a translated line needs more lines than the slot allows
- **THEN** the text is shrunk or truncated with an ellipsis and the panel dimensions do not change

#### Scenario: Empty translation
- **WHEN** a recognized line has no translation and no placeholder is configured, and no older line remains visible
- **THEN** the panel is hidden rather than showing an empty box

#### Scenario: Empty panel
- **WHEN** there is no current, previous, or pending line to display
- **THEN** the panel is hidden rather than showing an empty box

### Requirement: Overlay lifecycle
The overlay SHALL be visible while the dialogue panel contains at least one current, previous, or pending line according to the active pacing policy and the configured history linger time. It SHALL NOT hide when a new source line replaces an older line. It SHALL hide immediately on pause, capture loss, overlay error, or application exit, and SHALL hide after the configured inactivity time when no line remains active.

#### Scenario: New line keeps the panel visible
- **WHEN** a new subtitle is recognized while an older translation is displayed
- **THEN** the panel remains visible, keeps the older translation in a previous slot, and reserves the current slot for the new line

#### Scenario: Pending line
- **WHEN** a line has been recognized but its translation is not ready
- **THEN** the panel remains visible and shows the pending placeholder in that line's reserved slot

#### Scenario: Pause
- **WHEN** the user pauses translation from the tray
- **THEN** the overlay is hidden immediately

#### Scenario: Capture lost
- **WHEN** the capture session ends or the monitor disappears
- **THEN** the overlay is hidden and no orphan surface remains on screen

#### Scenario: Application exit
- **WHEN** the application quits
- **THEN** the overlay surface is destroyed before the process exits

#### Scenario: Inactivity
- **WHEN** no current or pending line remains and the configured history linger time has elapsed
- **THEN** the panel is hidden

## ADDED Requirements

### Requirement: Fixed dialogue panel
The overlay SHALL render a fixed-size dialogue panel whose width, height, and screen position are computed from the configured style and output when the style, output, or capture region changes. Adding, updating, or clearing display lines SHALL NOT resize or reposition the panel while it is visible.

#### Scenario: Same geometry for different content
- **WHEN** the panel shows a one-line translation and later a three-line translation
- **THEN** both are rendered inside the same panel rectangle

#### Scenario: Style change
- **WHEN** the user changes the font size, slot count, or per-slot line capacity
- **THEN** the panel is laid out again once with the new fixed dimensions and remains stable afterwards

#### Scenario: Output change
- **WHEN** the overlay moves to a different output or the capture region changes
- **THEN** the panel is placed again using the existing fixed dimensions

### Requirement: Reserved dialogue slots
The overlay SHALL assign a fixed slot to each recognized source line before its translation is available and SHALL display a configurable placeholder in that slot until the translation replaces it in place. Slots SHALL be ordered by recognition sequence, and a pending slot SHALL NOT be removed before its translation is displayed or the panel is hidden.

#### Scenario: Pending line shows a placeholder
- **WHEN** a line has been recognized and its translation has not arrived
- **THEN** its slot shows the configured placeholder instead of being empty or omitted

#### Scenario: Translation fills the reserved slot
- **WHEN** the translation for a pending line arrives
- **THEN** it replaces the placeholder in the same slot without moving the panel or the other lines

#### Scenario: Multiple pending lines
- **WHEN** several lines are recognized before any translation completes
- **THEN** each receives a slot in recognition order and each shows its own placeholder

#### Scenario: Placeholder style
- **WHEN** the placeholder is configured as source text, dots, or none
- **THEN** the pending slot renders that placeholder style

#### Scenario: Pending slot survives newer lines
- **WHEN** a newer line is recognized while an older line is still pending
- **THEN** the older pending slot remains in the history and is not silently removed

### Requirement: Dialogue history
The overlay SHALL keep the newest line in the current slot and older lines in previous slots above it, dimming previous lines by a configurable amount. The current slot SHALL keep a stable screen position, and when the configured capacity is exceeded the oldest line SHALL leave from the top.

#### Scenario: Previous line above
- **WHEN** a translation is displayed while an older translation exists
- **THEN** the older translation appears in the slot above the current translation with the configured dimming

#### Scenario: New current line
- **WHEN** a new translation becomes current
- **THEN** it occupies the current slot and the former current line moves to the previous slot

#### Scenario: Oldest leaves from the top
- **WHEN** the number of displayed lines exceeds the configured history capacity
- **THEN** the oldest line leaves from the top and all remaining lines keep their relative order

#### Scenario: Empty history slots
- **WHEN** fewer lines exist than the configured history capacity
- **THEN** the empty slots remain above the current slot and do not move it

#### Scenario: Pending line in history
- **WHEN** a pending line moves from the current slot to a previous slot because a newer line was recognized
- **THEN** its translation still fills that previous slot when it arrives
