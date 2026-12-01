# Design

## Context

See `proposal.md` for the motivation and the modified `subtitle-overlay` delta for
the required behavior.

In-place rendering lives in `crates/overglot-overlay/src/layout.rs`.
`TextRenderer::render_in_place_into` paints a transparent, region-sized pixmap and
calls `draw_in_place_block` for every current block and for the fading previous
phrase. `draw_in_place_block` clips the block rectangle to the surface, fills it
with the configured background, and calls `fit_card_text`.

`fit_card_text` derives a font size from the source card height, shapes the text at
the card width, and reduces the size in 2 px steps down to
`in_place_font_floor`. If the text still needs more lines than the card height
allows, `shape_fitted_aligned` truncates it with an ellipsis. The source rectangle
is therefore a hard ceiling on both font size and line count.

The overlay surface is created by `InPlaceGeometry` with exactly the OCR region's
size at `request.avoid_region()`. Cards cannot be drawn outside it, and changing
that geometry would change the layer-shell surface on every content update.

## Goals / Non-Goals

**Goals:**

- Let a current in-place card expand inside the existing OCR region surface so a
  longer translation is shown in full instead of being ellipsized.
- Keep the existing compact behavior when the text fits the source rectangle, and
  keep the existing shrink-to-floor step before any growth.
- Keep the fading previous phrase in its transition rectangle.
- Keep the change local to the renderer and its tests; no new settings, profile
  fields, or pipeline state.

**Non-Goals:**

- Enlarging or repositioning the layer-shell surface, or allowing cards outside
  the OCR region.
- Collision avoidance between grown cards and neighboring blocks.
- Changing how blocks are recognized, grouped, translated, or reconciled.
- Changing panel-mode rendering or the previous-phrase animation timing.

## Decisions

### D1: Grow in the renderer, not in the pipeline

The pipeline only knows pixel rectangles; it has no font metrics. The renderer
already shapes the translation and knows the real line count, so it is the only
layer that can decide how much room the text needs. `InPlaceBlock` keeps its source
rectangle, and every render derives the same grown rectangle from the same text,
style, and surface size.

Alternative rejected: expand rectangles in `crates/overglot-app/src/pipeline/state.rs`
before sending `InPlaceContent`. It would need font shaping in the pipeline, and it
would feed a synthetic rectangle back into reconciliation and the previous-phrase
transition.

### D2: Growth stays inside the region-sized surface

`InPlaceGeometry` keeps the surface at `avoid_region` size. A grown card is clamped
to that surface. This avoids resizing and repositioning the layer-shell surface
whenever a translation changes, and it avoids drawing translucent chrome outside
the area the user selected for OCR.

Alternative rejected: create the surface with extra room around the region. It
changes layer-shell geometry, margins, and the previous-phrase coordinate space on
every content update, and it draws cards over parts of the game the user did not
select.

### D3: Compact fit first, growth only on overflow

`draw_in_place_block` first runs the existing fit against the source rectangle. If
the text fits, the card stays exactly where it is today. Only when the floor size
would still truncate does the renderer compute a grown card. This keeps short and
medium translations visually unchanged and limits growth to the reported defect.

The growth pass tries font sizes from the card's preferred size
(`in_place_font_size` based on the source height) down to the existing floor. For
each size it computes the smallest card that holds the full text:

1. Shape the text at a large width to measure its natural single-line width.
2. Set the card width to `max(source width, natural width + 2 * padding)`, capped
   at the surface width, and center it on the source rectangle's center. Clamp the
   card horizontally so it stays inside the surface.
3. Shape at that width and add the padding to get the required card height.
4. If the height exceeds the surface, retry at the full surface width; if it still
   exceeds the surface, try the next smaller font size.
5. Place the card at the source top when the bottom stays inside the surface;
   otherwise shift it up so the bottom touches the surface edge. Clamp to the top.

The first size that fits is used. If no size down to the floor fits, the card is
placed in the largest available rectangle (surface width and height) and the
existing ellipsis path runs, so the card still stays fully inside the region.

Alternative rejected: grow width only, or height only. Width growth keeps a
one-line translation readable without making the card tall; height growth handles
wrapped text and cards that are already at the surface width.

Alternative rejected: always grow at the preferred size. It would make small
overflow cases cover more of the game than the current shrink step, and the shrink
is still needed when the region is nearly full.

### D4: Previous phrase keeps the compact fit

`render_in_place_into` passes a `grow` flag: true for current blocks, false for
`content.previous()`. The previous phrase is drawn on top of the current card and
slides into a history rectangle sized from its source block; letting it grow would
cover the current translation and break the "current card is not resized by the
animation" contract. Its ellipsis fallback is unchanged.

### D5: Reuse the existing shaping primitives

No new shaping library or cache is needed. The growth pass uses `shape_aligned`,
`measure`, `in_place_padding`, `in_place_font_floor`, and `in_place_font_size`.
The final drawing still uses `draw_buffer_at` and the existing premultiplied-alpha
composition, so text color, alignment, and previous-line dimming behave exactly as
they do now.

A small `CardFit` value (rectangle, buffer, padding, size, complete flag) is
returned by a renderer method so the geometry can be tested without reading pixels.
`draw_in_place_block` fills the final rectangle and draws the buffer at
`rect.top_left + padding`.

## Risks / Trade-offs

- **A grown card can overlap a neighboring card or HUD element.** → Growth only
  happens when the text would otherwise be unreadable; source order and drawing
  order are unchanged, and the region remains the hard boundary.
- **A grown current card can reach into the rectangle where the previous phrase is
  about to land.** → The previous phrase is drawn last and stays on top, so it
  remains readable during the transition; its target is still derived from source
  rectangles and is not changed by this fix.
- **The OCR region can be too small for a very long translation.** → The renderer
  falls back to the current shrink-and-ellipsis path inside the surface, and the
  guide tells the user to enlarge the region or use panel mode.
- **Growth adds a second shaping pass when overflow is detected.** → It runs only
  for the rare truncated card and reuses the existing `FontSystem`; the normal
  compact path is unchanged.
- **The renderer and the pipeline disagree about the card's on-screen rectangle.**
  → The pipeline only uses source rectangles for reconciliation and the
  previous-phrase animation; the displayed rectangle is derived deterministically
  in the renderer from that source rectangle and the text.

## Migration Plan

No migration. The change is renderer-only, has no persisted state, and needs no
configuration change. Rollback is a code revert; existing saved profiles continue
to load.

## Open Questions

None.
