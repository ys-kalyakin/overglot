# region-picker Specification

## Purpose

Lets the user choose the subtitle rectangle directly on the live game output through a fullscreen, dimmed selection surface.

## Requirements

### Requirement: Fullscreen selection over the live output

The system SHALL present the region picker as a fullscreen surface on the target game output, above normal and fullscreen windows, with the live output visible and dimmed outside the selection. The picker SHALL NOT require an active capture session, a captured preview frame, or a portal permission grant.

#### Scenario: Live game remains visible

- **WHEN** the picker is open
- **THEN** the game is visible through the dimmed surface and the subtitle area can be positioned against the live frames

#### Scenario: Before capture permission

- **WHEN** no portal permission has been granted or capture is stopped
- **THEN** the picker still opens on the game monitor and selection works

#### Scenario: Selection highlight

- **WHEN** the user has drawn a selection
- **THEN** the area inside the rectangle is undimmed and outlined and the rest of the output stays dimmed

### Requirement: Target output selection

The picker SHALL open on the configured game monitor when one is set. Otherwise it SHALL use the output reported by the active capture session. When neither is available it SHALL use the only enabled output; if several outputs are possible, it SHALL fail and ask the user to choose the game monitor. The picker SHALL NOT open on an arbitrary output.

#### Scenario: Configured monitor

- **WHEN** `capture.output` names a connected monitor
- **THEN** the picker covers that monitor

#### Scenario: Automatic monitor during capture

- **WHEN** no monitor is configured and capture is running
- **THEN** the picker covers the output that calibration matched to the capture stream

#### Scenario: Single monitor before capture

- **WHEN** no monitor is configured, capture is stopped, and exactly one output is enabled
- **THEN** the picker covers that output

#### Scenario: Ambiguous monitor before capture

- **WHEN** no monitor is configured, capture is stopped, and several outputs are enabled
- **THEN** the picker does not open and asks the user to choose the game monitor

#### Scenario: Configured monitor is missing

- **WHEN** the configured monitor is not connected
- **THEN** the picker does not open, reports which monitor is missing, and keeps the saved region

### Requirement: Pointer selection

The picker SHALL let the user draw a rectangular selection by dragging. Coordinates SHALL be clamped to the output and stored as normalized fractions. A normal drag SHALL replace the draft and clear all cutouts. A click without movement SHALL NOT create a region. The saved region SHALL remain outlined as a reference until a new selection is confirmed.

#### Scenario: Draw a region

- **WHEN** the user presses, drags, and releases over the game
- **THEN** the draft rectangle follows the pointer and represents the subtitle area

#### Scenario: Click without dragging

- **WHEN** the user presses and releases without moving
- **THEN** no draft is created and the saved region is unchanged

#### Scenario: Drag past the edge

- **WHEN** the drag leaves the output bounds
- **THEN** the selection is clamped to the visible output

#### Scenario: New base selection clears cutouts

- **WHEN** the user draws a new base rectangle after adding cutouts
- **THEN** the new draft contains no cutouts

#### Scenario: Previous region reference

- **WHEN** the picker opens with a saved region
- **THEN** the saved rectangle is outlined so it can be compared with a new draft

### Requirement: Explicit confirmation and cancellation

The picker SHALL stay open until the user confirms or cancels. Enter or a double-click SHALL confirm a valid draft; Esc or a right-click SHALL cancel. Cancelling SHALL keep the previous saved region and its cutouts. Confirming SHALL save the draft rectangle together with its cutouts. Confirming without a draft SHALL keep the picker open and explain that a selection is required.

#### Scenario: Confirm with the keyboard

- **WHEN** a draft exists and the user presses Enter
- **THEN** the picker closes, the draft becomes the saved region, and the region is applied immediately

#### Scenario: Confirm with the pointer

- **WHEN** a draft exists and the user double-clicks
- **THEN** the picker closes and saves the draft

#### Scenario: Confirm with cutouts

- **WHEN** a draft with cutouts exists and the user confirms
- **THEN** the picker closes and the saved region includes those cutouts

#### Scenario: Cancel with the keyboard

- **WHEN** the user presses Esc
- **THEN** the picker closes and the previously saved region and cutouts remain unchanged

#### Scenario: Cancel with the pointer

- **WHEN** the user right-clicks
- **THEN** the picker closes and the previously saved region and cutouts remain unchanged

#### Scenario: Confirm without a draft

- **WHEN** the user presses Enter or double-clicks without drawing
- **THEN** the picker stays open and displays a message asking for a selection

### Requirement: Edge-attached cutouts

The picker SHALL let the user add rectangular cutouts with Shift+drag. Each cutout SHALL use normalized output coordinates, lie inside the base rectangle, and share a non-zero-length segment with at least one base edge. The dragged rectangle SHALL be clipped to the base. An invalid cutout SHALL keep the picker open, explain the problem, and leave the draft unchanged.

#### Scenario: Add an edge cutout

- **WHEN** the user Shift+drags a rectangle that touches a base edge
- **THEN** the cutout is added to the draft

#### Scenario: Corner cutout

- **WHEN** the Shift+dragged rectangle touches two adjacent base edges
- **THEN** the corner cutout is accepted

#### Scenario: Cutout clipped to the base

- **WHEN** the Shift+drag extends beyond the base rectangle
- **THEN** the added cutout is clipped to the base rectangle

#### Scenario: Interior rectangle rejected

- **WHEN** the Shift+dragged rectangle does not touch any base edge
- **THEN** the cutout is rejected and the draft is unchanged

#### Scenario: Cutout removing the whole region rejected

- **WHEN** the cutouts would cover the entire base rectangle
- **THEN** the new cutout is rejected and the draft is unchanged

#### Scenario: Cutout without a draft

- **WHEN** the user Shift+drags while no draft exists
- **THEN** the saved region becomes the draft and the cutout is added to it

### Requirement: Overlapping cutouts

Overlapping cutouts SHALL be accepted and SHALL mask as the union of their areas. A new cutout that fully contains an existing cutout SHALL replace the contained cutout.

#### Scenario: Overlapping cutouts accepted

- **WHEN** the Shift+dragged rectangle overlaps an existing cutout
- **THEN** the new cutout is added and the excluded area is their union

#### Scenario: Larger cutout replaces a contained one

- **WHEN** the Shift+dragged rectangle fully contains an existing cutout
- **THEN** the containing cutout replaces the contained one instead of being stored twice

### Requirement: Cutout visibility and lifecycle

The picker SHALL render each cutout as a dimmed area with an outline distinct from the base outline and SHALL include a Shift+drag hint in its guidance. Saved cutouts SHALL be visible when the picker reopens.

#### Scenario: Saved cutouts visible

- **WHEN** the picker opens with a saved region that has cutouts
- **THEN** those cutouts are shown as excluded areas

#### Scenario: Cutout rendering

- **WHEN** a draft contains a cutout
- **THEN** the cutout area remains dimmed and is outlined distinctly from the base selection

#### Scenario: Guidance mentions cutouts

- **WHEN** the picker is open
- **THEN** its guidance explains that Shift+drag adds an excluded piece

### Requirement: Minimum subtitle region

The picker SHALL reject a selection smaller than 32x16 pixels in the capture stream when capture geometry is known, or in the physical output otherwise. A rejected selection SHALL keep the picker open, explain the minimum, and SHALL NOT change the saved region.

#### Scenario: Selection is too small

- **WHEN** the user confirms a rectangle below the minimum size
- **THEN** the picker stays open with an explanation and the saved region is unchanged

#### Scenario: Minimum size is accepted

- **WHEN** the user confirms a rectangle of exactly 32x16 pixels in the relevant geometry
- **THEN** the region is accepted

#### Scenario: Capture geometry is unknown

- **WHEN** no capture stream is active
- **THEN** the minimum is evaluated against the physical output size

### Requirement: Exclusive picker input

While the picker is open it SHALL receive pointer and keyboard input over its surface and SHALL prevent that input from reaching the game. It SHALL release keyboard interactivity when it closes so the game regains focus.

#### Scenario: Input does not reach the game

- **WHEN** the user clicks or drags on the picker
- **THEN** the game does not receive the pointer events

#### Scenario: Keyboard is available without clicking

- **WHEN** the picker is open
- **THEN** Enter and Esc work even if the pointer has not entered the surface

#### Scenario: Game regains focus

- **WHEN** the picker closes
- **THEN** keyboard interactivity is released and the previously focused game can receive input again

### Requirement: Pipeline isolation while picking

While the picker is open the system SHALL hide the dialogue overlay and SHALL stop feeding captured frames to OCR and translation. After the picker closes, a dialogue line that is still active SHALL become visible again.

#### Scenario: Overlay is hidden

- **WHEN** the picker opens while a translation is on screen
- **THEN** the dialogue overlay is hidden and does not cover the game or the picker

#### Scenario: Picker is not processed as a subtitle

- **WHEN** the picker is visible and capture is running
- **THEN** frames containing the picker surface are not sent to OCR

#### Scenario: Overlay returns after cancellation

- **WHEN** the picker is cancelled while a dialogue line is still active
- **THEN** that dialogue panel becomes visible again

### Requirement: Picker failures leave state unchanged

If the session cannot provide layer-shell, a pointer, or a usable target output, the picker SHALL fail with an explanatory error, SHALL NOT change the saved region, and SHALL NOT fall back to a normal window or an in-settings preview. If the compositor closes the picker surface, the session SHALL end as cancelled.

#### Scenario: Layer-shell is unavailable

- **WHEN** the compositor does not advertise layer-shell
- **THEN** the picker reports that on-screen selection is unavailable and the saved region is unchanged

#### Scenario: No pointer capability

- **WHEN** the seat provides no pointer
- **THEN** the picker reports that selection is unavailable and exits without saving

#### Scenario: Surface is closed externally

- **WHEN** the compositor closes the picker surface
- **THEN** the picker exits, treats the session as cancelled, and keeps the saved region

### Requirement: Geometry changes while picking

When the output geometry or scale changes while the picker is open, the picker SHALL redraw at the new size and keep the draft and saved region as normalized fractions. If the target output disappears, the picker SHALL end as cancelled and keep the saved region.

#### Scenario: Resolution changes

- **WHEN** the output mode changes while the picker is open
- **THEN** the surface and selection are redrawn at the new geometry

#### Scenario: Output disappears

- **WHEN** the target output is disconnected while the picker is open
- **THEN** the picker closes without changing the saved region
