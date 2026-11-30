# Overlay

The overlay is a click-through `zwlr_layer_shell_v1` dialogue panel on the
`overlay` layer. It renders the current and previous translations with
`cosmic-text` and `tiny-skia` and never takes pointer or keyboard input.

## Backend

`crates/overglot-overlay/src/backend.rs` runs a dedicated Wayland connection
and `calloop` event loop on its own thread. Each `OverlayRequest` names the
target output, the OCR region to avoid, the style, and the display mode.

Surface properties:

- layer: `overlay`
- namespace: `overglot`
- anchor: top-left
- size: the panel width from `PanelLayout` and the height for the current
  number of populated slots, not the full output
- margins: the anchored logical `x`/`y`, updated when the height changes
- keyboard interactivity: `none`
- exclusive zone: `-1`
- input region: **empty** (set immediately before the first commit)
- buffer: `wl_shm` ARGB8888, premultiplied, integer buffer scale

The output is matched by its Wayland connector name (`HDMI-A-1`, etc.). If the
output cannot be found, `create` fails with an `Unavailable` error instead of
drawing on the wrong monitor.

`PanelGeometry` computes the scale, scaled style, maximum physical width, and a
placement anchor from the maximum panel height when the surface is created.
`show(panel)` renders the populated slots, derives the logical height, and calls
`set_size`/`set_margin` only when the resulting geometry differs from the
current one. After a resize it commits the size and waits for the compositor's
configure event before attaching the new buffer. Content updates at the same
slot count only replace the buffer.

`hide()` attaches a fully transparent buffer at the current panel size instead
of shrinking the surface to 1x1 at the origin. If a resize is still waiting for
configure, the transparent buffer is attached from the configure handler.

The overlay thread keeps one `TextRenderer` (FontSystem + SwashCache) for the
surface lifetime. The app's main thread is never involved in rendering.

## In-place mode

`overlay.mode = "in_place"` (stored per profile) draws opaque translated cards
over the recognized OCR blocks instead of one dialogue panel. The surface is
exactly the OCR region: it anchors to the region's logical origin, is sized to
the region, and stays transparent everywhere outside a card. The OCR block
rectangles are region-local physical pixels, so cards land on the original
labels; the existing rounded-integer buffer scale applies.

Each card uses the configured background color, forced fully opaque so the
source text cannot show through, and the configured text color and font. Text
is centered horizontally inside the card. The font starts from the card height,
so a tall box gets larger text than the
panel setting; growth is capped at 1.5× the configured size so a tall box does
not look oversized. If the full translation does not fit, the text is wrapped
and reduced in 2 px steps, then ellipsized when even the card-height minimum
would overflow. Cards are square and do not sample the game background or
match its font. A card that falls partly outside the region is clipped to the
surface.

The previous dialogue phrase starts at its last on-screen rectangle and slides
above the current card over about 240 ms with an ease-out curve, while its card
and text alpha fade to `overlay.style.previous_alpha` (0.5 by default). The
current card is drawn first and the moving previous card is drawn on top, so a
new line is revealed underneath as the old one moves away. The current card is
not replaced or resized by the animation. The previous phrase then stays for
`pipeline.linger_ms` and disappears without moving the current card.

Dense menu grids are ignored: the pipeline draws nothing over them and hides
any current card. In-place cards resume when dialogue returns.

In-place content has no history, pending slots, placement, gap, or manual
coordinates, and the pipeline records no history for it. The mode always
overlaps the captured region, so **KWin capture exclusion is mandatory**. If
the KWin bridge is unavailable or fails, the app reports an actionable error
and shows no in-place content; switching the profile back to `panel` keeps the
adjacent **below**/**above** placements usable. Hiding or replacing the content
leaves the surface in place and only changes its pixels.

Known limits: an animated or detailed background makes a flat card more
visible than Kizurium-style sampled patches; a long translation may need a
smaller font or be ellipsized; and each OCR block is translated independently.
Closely stacked source lines are grouped into one translation and one card
covering both source rectangles.

## Update path

`OverlayHandle::show` stores the panel in a latest-wins mailbox and pings the
overlay thread; it returns after acceptance without waiting for rendering. If
updates arrive faster than the renderer, the thread renders only the newest
panel and counts the older accepted panels as superseded before shaping them.
The thread reports `OverlayEvent::Rendered` (with duration), `Superseded` (with
the discarded count), and `Failed` events through `OverlayHandle::poll_event`;
the runtime drains them in its periodic service loop.

`hide` and `destroy` are still synchronous and ordered. They clear a pending
show, increment a render invalidation epoch, and then use the ordered control
channel: `hide` waits for its acknowledgement and `destroy` joins the thread.
A render that started before the epoch changed is not attached to the surface.
A closed handle or a finished overlay thread makes the next `show` return
`Unavailable` instead of silently accepting a panel.

Each commit uses a small ring of `wl_shm` buffers keyed by panel size. A buffer
is reused only when the compositor has released it (`Buffer::canvas` reports it
writable); otherwise a new buffer is allocated. Every rendered panel carries a
content version that advances only when the rendered pixels change, and the
ring records the version written into each buffer. A reused buffer receives an
incremental copy only when it holds the immediately previous content version,
because that is the only case where the scratch damage describes the complete
delta. A buffer that already holds the current version needs no copy. A new
buffer, a buffer from an older update, a size change, or a style change copies
the whole panel and damages the whole surface, so a stale slot from an earlier
history update can never survive into the committed frame.

After a commit the surface requests a `wl_surface.frame` callback. While a
frame is outstanding, a newer prepared panel normally waits and is drawn on
the callback, so the overlay commits at most once per compositor frame. If no
callback arrives within 50 ms (compositors may not deliver one while the screen
is static), the next accepted panel is committed immediately instead of
freezing. A commit that was deferred this way forces the next copy to cover the
whole panel, so updates accumulated across deferred frames cannot be lost.
Hide bypasses frame pacing and removes the surface immediately.

Render-only benchmark (no Wayland connection required):

```sh
cargo run --release -p overglot-overlay --example overlay-bench
cargo run --release -p overglot-overlay --example overlay-bench -- --full
```

The default mode reuses `PanelScratch` and measures the incremental path;
`--full` uses a fresh scratch for each update as the full-redraw baseline. The
table reports first-update, steady-state, and full-panel copy milliseconds for
1, 2, and 5 slots at 1x and 2x.

## Diagnostics

The overlay reports asynchronous events to the runtime, which feeds the
pipeline diagnostics:

- `overlay_renders`: number of completed renders.
- `overlay_last_render_ms`: duration of the most recent render, in
  milliseconds.
- `overlay_superseded_updates`: number of accepted panels discarded before
  rendering because a newer panel replaced them.

The runtime logs `overlay rendered` and `overlay updates superseded` at debug
level. A render failure drops the overlay handle, reports it through the tray
status as an overlay error, and recreates the surface on the next panel.

## Panel content

`overglot-core` defines the content API:

- `PanelEntryKind`: `current`, `previous`, or `pending`.
- `PanelEntry`: text, kind, and whether it is a placeholder.
- `PanelContent`: entries ordered oldest to newest.

The newest entry maps to the bottom slot; older entries fill upward; missing
entries leave their slots empty. Every recognized line gets an entry even when
it has no text yet, so a blank pending placeholder never shifts the lines above
it.

`OverlayHandle::show(&PanelContent)` replaces the content. `hide()` removes it.
`destroy()` releases the surface.

## Rendering

`crates/overglot-overlay/src/layout.rs`:

- `PanelLayout::new` computes the maximum width and height used for placement.
  It reserves `slot_lines` for every possible slot. `PanelLayout::with_slot_lines`
  computes the compact layout from the actual rendered lines of each populated
  slot; only the newest slot may exceed `slot_lines`:

  ```text
  line_height = font_size * 1.25
  slot_gap    = font_size * 0.3
  max_slots   = history_slots + 1
  width       = min(max_width_px, output_width)
  height      = 2 * padding
                + sum(max(1, lines_i) * line_height)
                + slot_gap * (populated_slots - 1)
  ```

- The renderer keeps the newest `max_slots` entries, shapes previous entries
  at `slot_lines` and then the newest entry at the remaining budget, and draws
  only the lines that actually contain text. A blank placeholder still reserves
  one line. There is no trailing slot gap and no unused line capacity below the
  bottom line.
- The newest entry stays in the bottom slot; empty history slots are not part
  of the pixmap.
- Each entry is shaped independently inside `available_width = width -
  2 * padding`. Previous entries are limited to `slot_lines` lines.
- The newest entry uses the remaining output-space budget instead of
  `slot_lines`: it wraps to its full text and grows the panel. The backend
  passes a physical height budget derived from the placement anchor and the
  output (and, for `manual`, the OCR region boundary), so the panel never leaves
  the screen. Only when the full text cannot fit does the newest entry truncate
  with an ellipsis.
- Previous text that exceeds the slot is truncated with an ellipsis; overflow
  never adds a dialogue slot or changes the width. The truncation point is
  found by binary search over character prefixes.
- Current entries use the full text alpha. Previous entries use
  `previous_alpha`. Pending placeholders use a lower alpha derived from
  `previous_alpha` (at least 0.35) so they read as provisional.
- `placeholder = source` draws the recognized source text, `dots` draws an
  ellipsis, and `none` draws nothing in the reserved slot.
- Intentional line breaks are preserved: a two-line source renders as two text
  lines inside one dialogue slot. For previous entries those lines count
  against `slot_lines`; the newest entry may use all the lines it needs within
  the output budget. A multi-line block never consumes a second dialogue slot.
- The background is one rounded rectangle for the whole panel; text is blended
  as premultiplied RGBA. The panel width is fixed, while the height follows the
  rendered lines, including the grown newest entry.

### Incremental rendering

`TextRenderer` keeps its shaped layouts in a bounded LRU cache (32 entries)
keyed by text and the effective line cap. The same text can therefore coexist
at `slot_lines` for a previous entry and at the current budget for the newest
entry. The cache is cleared when the font family, font size, or available text
width changes. A repeated line reuses its shaped buffer instead of shaping it
again.

The backend renders through `render_panel_into` with a reusable `PanelScratch`.
The scratch keeps:

- the rounded background pixmap, rebuilt only when the style or panel size
  changes;
- the last panel pixmap, so unchanged slots keep their pixels;
- a fingerprint of each slot's rendered text and alpha.

On each update the renderer compares fingerprints. Only changed slots are
cleared back to the cached background and redrawn. A style change, a size or
height change, a different visible slot count, or a missing pixmap triggers a
full redraw. The result carries `RenderDamage::Full` or the dirty slot indices;
an empty slot list means the panel did not change. `render_panel` remains the
convenience wrapper used by the settings preview and tests and always renders
into a fresh scratch, so it always takes the full path.

Tests cover cache hits, cache invalidation, per-slot damage, history
reordering, height and style changes, current-entry growth and shrinkage,
no-op updates, and pixel equality between an incremental sequence and a full
redraw.

Tests cover one-line and three-line history layouts, current-entry growth
beyond `slot_lines`, previous-entry truncation, output-budget truncation,
bottom-slot placement, upward fill, previous-line dimming, all placeholder
modes, output-width capping, intentional line breaks, rounded corners, empty
content, and renderer reuse.

## Positioning preview

`crates/overglot-overlay/src/positioner.rs`:

- The fullscreen positioning session builds a representative panel with every
  slot filled to `slot_lines`; existing entries keep their text and receive
  sample continuation lines when they are shorter.
- The panel is rendered with the maximum footprint height as its budget and
  blitted bottom-aligned inside the footprint outline. The preview therefore
  matches the live `manual` anchor, which keeps the panel's bottom edge at the
  footprint's bottom.

## Placement

`crates/overglot-overlay/src/placement.rs`:

1. `anchor` uses the **maximum** panel height and the profile's position mode.
2. For `below`, it records the top edge at `region.bottom + gap`; for `above`,
   the bottom edge at `region.y - gap`. Both center the panel horizontally on
   the OCR region and clamp it to the output.
3. For `overlay`, it records a vertical center on the OCR region, clamped so the
   maximum panel fits, and centers the panel horizontally.
4. For `manual`, it records the saved top-left of the **maximum footprint**,
   clamped so the footprint stays inside the output. The live panel is bottom-
   anchored to that footprint.
5. `anchored_rect` places the actual height against that anchor: the top edge is
   fixed for `below`, the bottom edge is fixed for `above` and `manual`, and the
   panel grows symmetrically for `overlay`. The newest entry may wrap beyond the
   maximum footprint, so the live panel can be taller than the footprint: it
   grows downward for `below`, upward for `above` and `manual`, and symmetrically
   for `overlay`.
6. Adjacent modes reject a rectangle that intersects the OCR region. `overlay`
   and `manual` allow it only when capture exclusion is active. The exclusion
   decision uses the maximum footprint. For `manual`, when the footprint is
   below a horizontally overlapping region, the render height budget stops at
   `region.bottom`, so a growing newest entry cannot enter the region without
   exclusion; a footprint that already overlaps is covered by the exclusion
   decision.

The anchor is chosen from the maximum height, so a small panel cannot flip to
another side or drift when the history grows. The actual panel may still exceed
the footprint when the newest entry wraps: `below` can use the space to the
output bottom, `above` to the top, `overlay` the full output height, and
`manual` the space above its fixed bottom edge (reduced to `region.bottom` for
a below-region footprint as described above). A zero gap still produces
adjacent, non-overlapping rectangles. Tests cover fitting, fallback, growth in
both directions from a stable edge, maximum-height side selection, edge
clamping, overlay centering and symmetric growth, manual clamping and upward
growth, current-entry growth beyond the footprint, manual growth stopping at
the region edge, impossible placement, overlay wider than the output, zero gap,
and an out-of-bounds region.

## Lifecycle

- `show(panel)` accepts the panel into the latest-wins mailbox and, on the first
  call, creates the layer surface and renders the populated slots. When the
  compact height changes (a new dialogue line or a changed wrapped-line count)
  it updates size and margin, commits, and waits for configure before drawing
  the new buffer. At the same height it only replaces the buffer.
- An overlapping panel first attaches a fully transparent buffer after the
  layer configure event. KWin announces the window, the capture-exclusion
  script marks it, and the runtime confirms the report before releasing the
  first visible draw. A timeout destroys the surface instead of showing an
  unexcluded panel.
- `hide()` attaches a fully transparent buffer at the current size. The surface
  remains at the current geometry, invisible and input-transparent. A hide that
  arrives during a pending resize is completed from the configure handler. Hide
  invalidates the buffer content versions and forces the next show to copy the
  whole panel, so showing the same panel again repaints it instead of leaving
  the transparent hidden buffer attached.
- `destroy()` sends `Shutdown`, stops the event loop, destroys the layer role,
  and joins the thread. `Drop` does the same.
- Compositor-initiated close stops the thread; later commands return
  `Unavailable`.
- The pipeline calls `hide` on pause, capture loss, and shutdown, and `destroy`
  on quit. A panel with no current, previous, or pending content is hidden
  rather than drawn as an empty box.
- A style, output, or region change recreates the surface once so the maximum
  geometry and anchor can be recomputed.
- A maximum panel that fits neither adjacent side reports a placement error and
  keeps the overlay hidden; the surface is not partially shown over the OCR
  region. `overlay` and `manual` positions remain available when capture
  exclusion is active.

## Verified on KDE

- Live pipeline run: a one-line translation showed a compact one-slot panel,
  new dialogue lines grew the height, the 4-slot history stayed visible while
  dialogue continued, and adjacent duplicate translations were not repeated.
- Production backend demo:
  `cargo run -p overglot-overlay --example overlay-demo -- HDMI-A-1`.
  On the reference KDE Plasma 6.8.3 Wayland session the demo showed a compact
  one-slot panel, then a two-slot panel, then a maximum-height panel with four
  populated slots, and destroyed the surface. No orphan surface remained after
  destroy. The checked-in screenshot predates this change.
- The minimal protocol spike in `docs/spikes/layer-shell.md` proved the same
  layer/empty-input-region combination above a fullscreen `xdg_toplevel` and
  click-through at the kernel level. The production backend uses the same
  sctk calls; the combined fullscreen + production click test is part of the
  end-to-end verification.
- The live KWin exclusion checks in `docs/spikes/kwin-capture-exclusion.md`
  mark a production layer-shell surface and confirm that a green panel
  contributes zero pixels to a full-desktop Spectacle screenshot.

## Known limits

- **Fractional scale:** the backend renders at a rounded integer buffer scale.
  At scale 1 it is exact; at 150%/175% the panel uses the nearest integer and
  can look slightly soft or small. A fractional-scale path
  (`wp_fractional_scale_v1`) is not implemented. This is the documented
  sharpness limitation.
- **Multi-monitor:** output selection is implemented by connector name, but
  only one physical output (2560x1440, scale 1) was available for manual
  verification. Multi-monitor and fractional-scale manual checks are still
  open.
- **Capture exclusion:** overlapping panels, and every in-place overlay,
  require KWin scripting and `Window.excludeFromCapture`. While the exclusion is active the panel is also
  absent from other KWin screencasts and screenshots; adjacent modes do not
  start the integration and remain visible to recordings. The overlap decision
  uses the maximum footprint, and manual growth is bounded so a panel below the
  region cannot create an overlap that the decision did not cover.
- **Manual coordinates:** `manual_x`/`manual_y` are the absolute logical
  top-left of the maximum footprint and are clamped, not scaled, after a
  resolution change. The live panel keeps its bottom edge at the footprint's
  bottom and grows upward. When the footprint is below a horizontally
  overlapping OCR region, growth stops at the region's bottom.
- **Fonts:** the panel uses the system sans-serif family. Cyrillic renders with
  the installed fonts; Japanese target output relies on the system CJK
  fallback.
- The panel may overlap desktop panels or other windows; non-overlap is only
  enforced against the OCR region, as specified.

## Translation history reader

The reader is a separate temporary `zwlr_layer_shell_v1` session, not the
passive overlay. `crates/overglot-overlay/src/history.rs` opens it on the game
output with a fullscreen dim buffer and a centered list panel; the passive
overlay remains click-through and is hidden while the reader is open.

Surface properties:

- layer: `overlay`
- namespace: `overglot-history`
- anchor: all edges (fullscreen)
- keyboard interactivity: `exclusive`
- exclusive zone: `-1`
- input region: the full surface
- buffer: `wl_shm` ARGB8888, premultiplied, integer buffer scale
- output: matched by connector name, like the passive overlay

`crates/overglot-overlay/src/layout.rs::render_history` shapes each retained
entry into a variable-height row. The translation uses the overlay font and
text color; the recognized source uses a smaller, dimmed style; a failed
translation keeps the source and adds a warning marker. The header shows the
title and page indicator, and the footer shows the close hint. An empty history
renders an empty state instead of failing to open. The page is rasterized in
full on each scroll or update; the reader updates rarely, so it does not use the
overlay's incremental damage path.

Controls: Up/Down move one entry, PgUp/PgDn move one page, Home/End jump to the
ends, the pointer wheel scrolls, and Esc, Enter, or a right-click closes. The
reader opens on the newest entry.

While the reader is open the runtime pauses OCR frame forwarding, hides the
passive overlay surface, and keeps the pipeline processing translations that
were already in flight. Those results update the list through the session's
command channel. Closing restores the latest available overlay panel and input
to the game. The reader needs no KWin capture exclusion because recognition is
paused; if the compositor closes the surface or the game output disappears, the
session reports `Closed` or an unavailable-surface error and the runtime
restores the overlay.

The reader lists the runtime's bounded in-memory history (200 entries). The
records are never persisted or logged, survive pause and settings changes, and
are cleared when the game profile changes or Overglot exits.
