# Design

## Context

See `proposal.md` for the motivation and the spec deltas for observable behavior.

The renderer currently shapes every visible entry with the same cap, `style.slot_lines`, and rejects any actual slot taller than that cap in `PanelLayout::with_slot_lines`. `PanelLayout::new` reserves `slot_lines` for every slot and is used for the maximum footprint, the placement anchor, and the capture-overlap decision. The live backend renders through `TextRenderer::render_panel_into` without a height budget; the settings preview and overlay positioner use the convenience `render_panel`/`render` methods.

Two constraints shape the implementation:

- The newest visible entry is not always `PanelEntryKind::Current`. Pending and provisional newest entries have `PanelEntryKind::Pending`, so “current” for wrapping must mean the last entry in the panel, not a kind.
- The capture pipeline decides whether KWin exclusion is required from the **maximum footprint** rectangle. A manual panel that does not overlap that footprint must not grow into the OCR region, or OCR could read the translation text.

## Goals / Non-Goals

**Goals:**

- Render the newest entry at its full line count and grow the panel while output space remains.
- Keep previous entries at `slot_lines` with the existing ellipsis behavior.
- Keep the panel inside the output and preserve the existing anchor and capture-safety rules.
- Support different caps for entries in one render without cache collisions or repeated cache clears.
- Make the settings preview demonstrate the new behavior and keep docs accurate.

**Non-Goals:**

- Changing the history reader line limits, translation token limits, OCR behavior, or font selection.
- Adding a configuration option, changing `slot_lines` defaults/ranges, or shrinking the font.
- Reworking placement, layer-shell surface lifecycles, or capture-exclusion detection.

## Decisions

### The newest entry is identified by position

`render_panel_into` will treat the last visible entry as the expandable one. The existing `PanelEntryKind` continues to control alpha only. This covers ready, failed, pending, and provisional entries without adding a new kind or changing `PanelContent`.

### The backend passes a physical height budget, not a line limit

`PanelGeometry` gains a method that returns the physical pixel height available to the whole live panel:

- `below`: `output.logical_height() - anchor.edge`
- `above`: `anchor.edge`
- `overlay`: `output.logical_height()`
- `manual`: `anchor.edge`, except when the panel’s x-range intersects the OCR region and the panel bottom is below the region, where the limit is `anchor.edge - avoid.bottom()`

The result is converted with `saturating_mul(scale).max(1)`. `show` passes it to a bounded render method.

The anchor is still chosen from the maximum footprint exactly as today. The budget only caps how far the live panel may grow; it does not move the anchor or the side choice. For adjacent modes the anchor is only accepted when the maximum footprint fits, so the budget is at least the footprint height. For `manual`, a footprint that does not overlap the region has its top at or below `avoid.bottom()`, so the region-limited budget is also at least the footprint height.

The manual cap is deliberate. The alternatives were:

- Extend the capture-exclusion envelope to the full possible growth. This would make many manual placements require exclusion (or be refused when exclusion is unavailable), even when the placed footprint is nowhere near the region.
- Disable current growth in `manual` mode. That would leave the original bug for manual users.

Capping at the region boundary keeps the existing exclusion decision valid and the panel readable up to the obstacle.

### Height allocation happens in the renderer

For each render:

1. Shape every visible entry except the last with `slot_lines`.
2. Sum the fixed content height: `2 * padding + sum(older_lines * line_height) + slot_gap * (visible - 1)`.
3. Subtract that from the physical budget and convert the remainder to lines with `floor`. Clamp the result to at least one line and, for the live path, to the budget.
4. Shape the newest entry with that cap.
5. Build `PanelLayout::with_slot_lines` from the actual line counts.

`PanelLayout::with_slot_lines` will allow only the **last** slot to exceed `slot_lines`; a non-last slot over the cap remains an error. `PanelLayout::new`/`with_slots` keep reserving `slot_lines` per slot for the maximum footprint. This preserves the anchor math and only relaxes the actual-layout validation.

The line calculation uses the same padding, line height, and gap constants as `PanelLayout`; the final layout height remains authoritative. If rounding would exceed the budget by a pixel, reduce the current cap by one line before shaping (never below one). A one-line minimum is safe because the budget is at least the maximum footprint height.

### Keep the existing render entry points and add bounded variants

Add:

- `TextRenderer::render_panel_into_bounded(panel, style, output_width, max_height, scratch)`
- `TextRenderer::render_panel_bounded(panel, style, output_width, max_height)`

The live backend uses the bounded `render_panel_into`. Existing `render_panel`/`render_panel_into` delegate with a generous default budget (the maximum footprint plus a fixed 64-line current allowance) so tests, examples, and the settings preview keep their signatures and cannot allocate an unbounded pixmap. The live path never uses that fallback.

`TextRenderer::render` (the localized positioner banner) delegates to the bounded path with a one-entry maximum-footprint budget, so the banner remains bounded by `slot_lines`. It is not a dialogue panel.

The alternative—adding a parameter to both existing methods—would churn every test and preview call site for no behavioral benefit.

### Shape cache keys include the effective line cap

`ShapeSignature` keeps only font size, font family, and available width; it will no longer include `max_lines`. `ShapedCache` keys become `(text, max_lines)`, and the LRU `order` tracks the same pair. The same text can then be cached at `slot_lines` (previous slot) and at the current budget (newest slot) without collision, and switching caps no longer clears the whole cache.

The history reader also uses `shape_fitted` with fixed caps; its behavior is unchanged apart from fewer cache clears.

### Capture overlap detection stays as is

`overlay_would_overlap` continues to use the maximum footprint. `below`/`above` grow away from the region, `overlay` is centered on it and already requires exclusion, and `manual` now cannot grow into the region unless the footprint already overlaps it. No new KWin exclusion path is needed.

### Preview and positioner

`build_preview_content` gets a current sample long enough to exceed the default `slot_lines` (for example a sentence that wraps to three or four lines at the preview width). `render_preview` can keep using the convenience renderer; the sample is bounded and the enlarged preview demonstrates the new wrapping. If the preview’s mock output is too small for the sample, the sample length is reduced rather than adding a separate preview budget.

The positioner’s maximum-panel sample keeps using `render_panel`; its existing sample is short, so its appearance is unchanged. The instruction banner stays on the bounded `render` path.

## Risks / Trade-offs

- **Extremely long current text still truncates at the physical limit.** This is unavoidable because the panel cannot leave the output. Mitigation: ellipsis at the last fitting line, documented behavior, and no arbitrary low cap in the live path.
- **Manual growth stops at the OCR region.** A user who expects the panel to use the whole screen upward will see an ellipsis earlier. Mitigation: this only happens when the footprint is below the region without overlapping it; the alternative is OCR reading the overlay. Document it next to manual placement.
- **Streamed current text can resize the panel line by line.** The surface and pixmap are recreated on height changes, just as they are when slots change today. Mitigation: keep the existing incremental slot damage; measure the render path in the existing overlay benchmarks and accept the resize cost unless it shows a regression.
- **Floating-point rounding can make a panel one pixel taller than the budget.** Mitigation: floor the computed current lines and subtract one line if the resulting layout would exceed the budget.
- **The 64-line default ceiling could theoretically truncate a convenience-API render earlier than a huge output.** It is a safety bound for tests, examples, and the preview; the live backend always passes the real output budget.
- **Cache entries double for the same text at two caps.** Mitigation: the existing 32-entry LRU is small but adequate for a panel with at most five slots; raise `SHAPE_CACHE_CAPACITY` only if profiling shows thrash.

## Migration Plan

No configuration or persisted-data migration. `slot_lines`, its range, and its default keep their meaning for previous entries. The change is released as a behavior fix; rollback is a code revert with no data implications. Docs and settings help text ship with the code.
