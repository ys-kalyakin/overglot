# Overlay

The overlay is a click-through `zwlr_layer_shell_v1` dialogue panel on the
`overlay` layer. It renders the current and previous translations with
`cosmic-text` and `tiny-skia` and never takes pointer or keyboard input.

## Backend

`crates/overglot-overlay/src/backend.rs` runs a dedicated Wayland connection
and `calloop` event loop on its own thread. Each `OverlayRequest` names the
target output, the OCR region to avoid, and the style.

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
  slot:

  ```text
  line_height = font_size * 1.25
  slot_gap    = font_size * 0.3
  max_slots   = history_slots + 1
  width       = min(max_width_px, output_width)
  height      = 2 * padding
                + sum(max(1, lines_i) * line_height)
                + slot_gap * (populated_slots - 1)
  ```

- `render_panel` keeps the newest `max_slots` entries, shapes each one first,
  and renders only the lines that actually contain text. A blank placeholder
  still reserves one line. There is no trailing slot gap and no unused line
  capacity below the bottom line.
- The newest entry stays in the bottom slot; empty history slots are not part
  of the pixmap.
- Each entry is shaped independently inside `available_width = width -
  2 * padding`, with at most `slot_lines` lines.
- Text that exceeds the slot is truncated with an ellipsis; overflow never adds
  a dialogue slot or changes the width. The truncation point is found by binary
  search over character prefixes.
- Current entries use the full text alpha. Previous entries use
  `previous_alpha`. Pending placeholders use a lower alpha derived from
  `previous_alpha` (at least 0.35) so they read as provisional.
- `placeholder = source` draws the recognized source text, `dots` draws an
  ellipsis, and `none` draws nothing in the reserved slot.
- Intentional line breaks are preserved.
- The background is one rounded rectangle for the whole panel; text is blended
  as premultiplied RGBA. The returned `RenderedOverlay` always has the fixed
  panel dimensions.

Tests cover fixed dimensions for one-line and three-line content, bottom-slot
placement, upward fill, previous-line dimming, all placeholder modes,
long-text truncation without resizing, output-width capping, intentional line
breaks, rounded corners, empty content, and renderer reuse.

## Placement

`crates/overglot-overlay/src/placement.rs`:

1. `anchor` tries the preferred side using the **maximum** panel height.
2. It records the side, the horizontal position centered on the OCR region and
   clamped to the output, and the region-facing edge: `region.bottom + gap` for
   `below`, `region.y - gap` for `above`.
3. `anchored_rect` places the actual height against that edge: the top edge is
   fixed below the region, the bottom edge is fixed above it.
4. If the maximum height does not fit on the preferred side, `anchor` tries the
   other side. If neither fits, placement fails and the overlay stays hidden.
5. The actual rectangle is checked against output bounds and the OCR region.

The side is chosen from the maximum height, so a small panel cannot fit below
and flip above when the history grows. A zero gap still produces adjacent,
non-overlapping rectangles. Tests cover fitting, fallback, growth in both
directions from a stable edge, maximum-height side selection, edge clamping,
impossible placement, overlay wider than the output, zero gap, and an
out-of-bounds region.

## Lifecycle

- `show(panel)` creates the layer surface on the first call and renders the
  populated slots. When the compact height changes (a new dialogue line or a
  changed wrapped-line count) it updates size and margin, commits, and waits for
  configure before drawing the new buffer. At the same height it only replaces
  the buffer.
- `hide()` attaches a fully transparent buffer at the current size. The surface
  remains at the current geometry, invisible and input-transparent. A hide that
  arrives during a pending resize is completed from the configure handler.
- `destroy()` sends `Shutdown`, stops the event loop, destroys the layer role,
  and joins the thread. `Drop` does the same.
- Compositor-initiated close stops the thread; later commands return
  `Unavailable`.
- The pipeline calls `hide` on pause, capture loss, and shutdown, and `destroy`
  on quit. A panel with no current, previous, or pending content is hidden
  rather than drawn as an empty box.
- A style, output, or region change recreates the surface once so the maximum
  geometry and anchor can be recomputed.
- A maximum panel that does not fit on either side reports a placement error and
  keeps the overlay hidden; the surface is not partially shown over the OCR
  region.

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
- **Fonts:** the panel uses the system sans-serif family. Cyrillic renders with
  the installed fonts; Japanese target output relies on the system CJK
  fallback.
- The panel may overlap desktop panels or other windows; non-overlap is only
  enforced against the OCR region, as specified.
