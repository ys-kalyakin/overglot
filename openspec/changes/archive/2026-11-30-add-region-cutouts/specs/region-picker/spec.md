# Spec Delta

## MODIFIED Requirements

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

## ADDED Requirements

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
