# Design

## Context

See `proposal.md` for motivation. The positioning session already computes the maximum footprint with `PanelLayout::new`, saves its top-left, and uses its height for dragging and clamping. Two rendering paths disagree with that footprint:

- `maximum_panel` fills `history_slots + 1` slots, but each slot holds one sample line instead of the configured `slot_lines` capacity, so the rendered panel is shorter than the footprint.
- `render_positioner_frame` blits the rendered panel at the footprint's top-left, while a confirmed manual position anchors the live panel's bottom edge at the footprint bottom.

The settings preview (`crates/overglot-app/src/settings_ui/preview.rs`) already renders a richer sample panel and bottom-anchors it through `placement::anchored_rect`; the positioner does not use that helper.

## Goals / Non-Goals

**Goals:**

- The representative panel in the positioning session fills the outlined maximum footprint.
- The preview panel's bottom edge matches the footprint bottom and the live manual anchor.
- The preview never renders taller than the footprint.

**Non-Goals:**

- Changing the maximum-footprint placement model, saved coordinates, drag clamping, or live panel growth.
- Changing the live overlay's dynamic height behavior.
- Extracting a shared sample-panel builder between the settings preview and the positioner.

## Decisions

### Fill each preview slot to `slot_lines`

`maximum_panel` will pad every entry to at least `style.slot_lines.max(1)` explicit lines:

- Keep existing panel entries and their kinds; append sample continuation lines when an entry has fewer lines than the capacity.
- Build missing history slots from `slot_lines` sample lines instead of one line.

This makes the rendered layout reach the maximum footprint height without introducing a separate render mode. Alternative: draw the maximum-footprint background and keep the short panel on top. Rejected because the panel background and text would still occupy only part of the frame, leaving a visible seam and preserving the misleading preview. Alternative: fill with blank lines. Rejected because the positioning panel is meant to show representative content and line capacity.

### Bound the preview render to the footprint height

Replace `render_panel` with `render_panel_bounded(..., maximum.height)` for the positioning preview. Existing entries may wrap or exceed `slot_lines`; the bound guarantees the pixmap cannot extend below the outlined footprint. Alternative: let `render_panel` use its default current-entry allowance and clip at blit time. Rejected because clipping would cut the panel background and text mid-line instead of letting the renderer truncate to the available budget.

### Bottom-align the panel inside the footprint

In `render_positioner_frame`, compute the blit origin as `frame_y + frame_height - panel.height` (saturating) instead of `frame_y`. The footprint outline and clamping remain unchanged. This matches `placement::anchored_rect`, which fixes the bottom edge for `manual` placement, so the preview and the confirmed live panel agree. Alternative: top-align and rely on exact fill. Rejected because future content changes or scale rounding could make the panel shorter, and the preview should remain truthful.

### Tests

- Extend `maximum_panel_fills_every_slot` to assert every entry has `slot_lines` lines and that existing current text is preserved as the first line.
- Add a render test asserting the preview rendered with the default style and bounded height has the same height as `PanelLayout::new`.
- Update `frame_places_the_panel_at_the_requested_position` to assert the panel is blitted at the footprint bottom.

## Risks / Trade-offs

- **Sample padding looks like real text** → The session is a positioning preview, not a translation reader; docs call it representative. Existing real entry text stays visible as the first line of its slot.
- **Narrow styles wrap sample lines and exceed the intended slot height** → The render is bounded to `maximum.height`; wrapping is truncated by the renderer and cannot extend the preview past the outline.
- **Bottom alignment changes an existing frame test** → Update the test to encode the new contract rather than preserving the old top-left assumption.

## Migration Plan

No data or configuration migration. The change is local to the positioning preview, docs, and tests.

## Open Questions

None.
