# Spec Delta

## Purpose

Displays translations in a non-interactive strip above game windows without stealing input and without overlapping the captured subtitle region.

## ADDED Requirements

### Requirement: Overlay above normal windows
On a supported compositor the overlay SHALL render above normal and fullscreen game windows and SHALL remain visible until hidden by the application. If the compositor refuses the overlay, the system SHALL report the failure and SHALL NOT silently fall back to a normal window.

#### Scenario: Fullscreen game
- **WHEN** a game is fullscreen and a translation is shown
- **THEN** the overlay strip is visible above the game

#### Scenario: Overlay refused
- **WHEN** the compositor rejects the overlay surface
- **THEN** the system reports that the overlay is unavailable and does not present a normal window as a working overlay

### Requirement: Non-interactive overlay
The overlay SHALL NOT accept pointer, touch, or keyboard input, and all input SHALL pass to the window beneath it.

#### Scenario: Click through
- **WHEN** the user clicks or drags over the overlay strip
- **THEN** the game receives the input and the overlay does not take focus

#### Scenario: Keyboard
- **WHEN** the overlay is visible
- **THEN** it never takes keyboard focus from the game

### Requirement: Non-overlapping placement
The overlay SHALL be placed outside the captured subtitle region. The system SHALL validate placement and SHALL NOT display the overlay over any part of the OCR region. When the preferred placement intersects the region, it SHALL choose the nearest valid position or report a configuration error.

#### Scenario: Preferred placement fits
- **WHEN** the configured overlay position does not intersect the OCR region
- **THEN** the overlay is shown at that position

#### Scenario: Preferred placement intersects
- **WHEN** the configured overlay position would cover part of the OCR region
- **THEN** the system moves it to the nearest non-overlapping position and preserves the setting's intent

#### Scenario: No valid placement
- **WHEN** no non-overlapping position fits on the output
- **THEN** the system reports a placement error and hides the overlay instead of covering the region

#### Scenario: No capture feedback
- **WHEN** the overlay is visible and frames are captured for OCR
- **THEN** the captured region contains only game content and never the translation text

### Requirement: Persistent appearance settings
The system SHALL persist the overlay anchor, offset, width policy, font size, text color, background opacity, and padding. Changes SHALL apply without restarting the application and SHALL place the overlay on the same output as the capture.

#### Scenario: Live style change
- **WHEN** the user changes the overlay font size or background opacity
- **THEN** the visible overlay updates immediately and the setting survives a restart

#### Scenario: Second monitor
- **WHEN** capture is configured on a non-primary monitor
- **THEN** the overlay appears on that monitor next to the captured region

### Requirement: Translation text rendering
The overlay SHALL render Cyrillic and Latin text with correct shaping, wrap long translations within the strip, preserve intentional line breaks up to a configurable maximum, and remain legible against game content through a configurable background.

#### Scenario: Long translation
- **WHEN** a translated line is wider than the configured strip
- **THEN** it wraps onto additional lines and remains within the monitor bounds

#### Scenario: Empty translation
- **WHEN** there is no translation to display
- **THEN** the overlay is hidden rather than showing an empty box

### Requirement: Overlay lifecycle
The overlay SHALL be visible only while a translation is shown according to the active stale-display policy. It SHALL hide immediately on pause, capture loss, overlay error, or application exit.

#### Scenario: Pause
- **WHEN** the user pauses translation from the tray
- **THEN** the overlay is hidden immediately

#### Scenario: Capture lost
- **WHEN** the capture session ends or the monitor disappears
- **THEN** the overlay is hidden and no orphan surface remains on screen

#### Scenario: Application exit
- **WHEN** the application quits
- **THEN** the overlay surface is destroyed before the process exits
