# Spec Delta

## ADDED Requirements

### Requirement: Stale-free buffer reuse

When the overlay commits an accepted panel into a reused shared-memory buffer, the visible surface SHALL contain exactly that panel. A buffer MAY receive an incremental copy only when it already contains the panel that immediately precedes the accepted one; otherwise the overlay SHALL copy the whole panel. A reused buffer SHALL NOT contribute rows from an older panel to the visible frame.

#### Scenario: Unchanged history slot during a partial update

- **WHEN** the current panel changes one slot while another history slot keeps the same text
- **THEN** the committed surface shows the unchanged history slot once and the changed slot from the accepted panel

#### Scenario: Buffer from an older update is reused

- **WHEN** the only writable buffer contains a panel two or more updates older than the accepted panel
- **THEN** the overlay copies the whole accepted panel before committing and no older row remains visible

#### Scenario: Placeholder is replaced by a translation

- **WHEN** a dots placeholder in one slot is replaced by the translated text while a previous row stays unchanged
- **THEN** the committed surface shows the translation in that slot, without the dots or an old row from the reused buffer

#### Scenario: Row leaves the history

- **WHEN** an evicted row disappears from the accepted panel while another row stays in the same slot count
- **THEN** the committed surface does not show the evicted row from a reused buffer

### Requirement: Repaint after hide

After the overlay is hidden, the next show SHALL repaint the panel even when its content is identical to the last panel shown before the hide. Hiding SHALL invalidate the reusable render state that would otherwise treat an unchanged panel as needing no draw.

#### Scenario: Same panel after hide

- **WHEN** a panel is hidden and then shown again with identical content
- **THEN** the panel is visible again instead of leaving the transparent hidden buffer attached

#### Scenario: Updated panel after hide

- **WHEN** a panel is hidden and then a different panel is shown
- **THEN** the surface displays the new panel without relying on pixels left over from before the hide
