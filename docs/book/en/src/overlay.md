# Overlay

The overlay displays translations above the game. In **Panel** mode it is a
click-through dialogue panel; in **In place** mode it draws opaque cards over
the recognized source text. Both are layer-shell surfaces on the game monitor
and never take pointer or keyboard input in their passive state.

## Panel mode

Panel mode keeps one fixed-width panel with the newest translation at the
bottom. Previous lines remain above it, dimmed by **Previous lines** opacity.
The panel uses the same horizontal anchor while the game runs, so a growing
line does not make it jump between sides of the screen.

The newest line wraps fully and may grow the panel within the available output
space. Previous lines are limited by **Lines per entry** and are ellipsized if
they exceed it. The panel height reserves one line for a pending entry, so an
empty placeholder does not shift the lines above it.

Pending entries can show:

- **Source** — the recognized source text;
- **Dots** — an ellipsis;
- **None** — nothing.

Set the placeholder style on the Overlay page or in
[Configuration](configuration.md#overlay).

## Placement

The panel can be placed in four ways:

| Placement | Position | KWin capture exclusion |
|---|---|---|
| **Below** | Under the subtitle region, centered horizontally | Not needed |
| **Above** | Above the subtitle region, centered horizontally | Not needed |
| **Overlay** | Centered over the subtitle region; may cover the source | Required |
| **Manual** | Absolute logical top-left of the panel footprint | Required if it overlaps the region |

The panel is anchored by its maximum footprint, not by the current line count,
so a short line does not flip the panel to another side. Below and Above grow
away from the subtitle region. Overlay grows symmetrically. Manual keeps the
bottom of the footprint fixed and grows upward.

Below and Above reject a position that intersects the OCR region. Overlay and
Manual may cover it only after KWin confirms the panel is excluded from
capture. If no adjacent side fits, the overlay stays hidden and reports a
placement error; it is not partially drawn over the subtitles.

### KWin capture exclusion

Overglot uses KWin scripting and `Window.excludeFromCapture` for overlapping
panels and every in-place overlay. The exclusion is active only while the panel
can cover the OCR region.

- While exclusion is active, the panel is also absent from other KWin
  screencasts and screenshots.
- Below and Above never start the integration, so they remain visible in
  recordings.
- If the KWin bridge is unavailable or fails, Overglot reports an actionable
  error. In-place mode shows nothing; switch to Panel with Below or Above for a
  setup that does not need exclusion.

The integration requires KDE Plasma on Wayland. It does not exist on other
compositors.

## Appearance

The Overlay page and the `[overlay]` section control:

- font family and size;
- text alignment — left, center, or right, shared by the panel and in-place cards;
- maximum width;
- text color and background color in `#RRGGBBAA`;
- padding and corner radius;
- number of previous lines and lines per entry;
- previous-line opacity and pending placeholder;
- four presets: **Default**, **Cinema**, **Compact**, **High contrast**.

Presets change appearance only, not position. Appearance is global; position
and mode belong to the active profile. Changes apply live and are saved after
500 ms.

The font picker lists installed families and offers the system sans-serif
default. If a selected font is missing, Overglot reports a fallback warning and
uses the system font. Japanese target text relies on the installed CJK fallback;
Cyrillic relies on the installed Cyrillic font.

## In-place mode

**In place** draws opaque translated cards over the recognized OCR blocks. The
surface covers exactly the subtitle region and is transparent everywhere
outside a card.

- Cards use the configured background, forced fully opaque so the source text
  cannot show through.
- Text follows the configured alignment, starts from the card height, and is capped at 1.5× the
  configured font size.
- A current translation that does not fit is first wrapped and reduced in 2 px
  steps. If it still would not fit, the card widens around the source block and
  then grows taller until the text fits inside the captured region. Text is
  ellipsized only when the whole region cannot hold it.
- A grown card is shifted and kept fully inside the region; the previous phrase
  never grows and stays in its transition rectangle.
- The previous phrase slides above the current card over about 240 ms and fades
  to **Previous lines** opacity. It stays for `pipeline.linger_ms` and then
  disappears without moving the current card.
- Dense menus with two or more short labels on a row are ignored and hide the
  current card. Cards resume when dialogue returns.
- Custom OCR filters and the dialogue-plausibility gate apply to each recognized
  block. Filtered or implausible blocks such as plates and counters produce no
  card, and a card already shown for them is removed.
- `pipeline.min_text_chars` is not applied, so short labels such as `MAP` can
  still be translated.
- Closely stacked source lines are grouped into one translation and one card.
  **Line grouping** chooses the rule. **Nearby lines** merges any vertically
  adjacent lines; **Shared background** merges only lines whose gap matches the
  visible plate, so separate bubbles and a name tab keep their own cards. A missing
  frame or a gap outside the captured region falls back to Nearby for that pair.

In-place mode has no history, pending slots, placement, gap, or manual
coordinates. It always overlaps the captured region, so KWin capture exclusion
is mandatory. It is a flat card, not a sampled patch of the game background, so
it is more visible on detailed or animated scenes. A long translation grows its
card within the captured region and can cover nearby interface elements; if the
region still cannot hold it, the text is ellipsized. Enlarge the region or use
panel mode to show all of it. Each grouped block is translated independently and
its card covers the grouped rectangle. A name drawn on the same plate as the
dialogue cannot be separated by the background test; use Nearby lines or a custom
filter if it must not be translated.

## Positioning the panel

Choose **Position on screen…** on the Overlay page, or **Position overlay…** in
the tray. A fullscreen
session opens on the game monitor with a representative panel:

- drag the panel to the desired place;
- press **Enter** or double-click to save;
- press **Esc** or right-click to cancel.

The preview shows the maximum footprint. The live panel keeps its bottom edge at
the footprint's bottom and grows upward. Manual coordinates are absolute logical
pixels and are clamped, not scaled, after a resolution change. Reset the
profile's position from the Overlay page if it no longer fits.

Positioning requires the game monitor and layer-shell. If the overlay cannot be
placed, the saved position is kept.

## Scale and multi-monitor limits

- The overlay renders at the nearest integer buffer scale. At 100% it is exact;
  at 150% or 175% it can look slightly soft or small. Fractional scaling is not
  implemented.
- Output selection uses the Wayland connector name. Multi-monitor placement is
  implemented, but only one output was available for manual verification.
- The panel can overlap desktop panels or other windows. Only the OCR region is
  protected from overlap.
- Moving the panel does not move the captured region, and changing profiles does
  not change the captured monitor.

## Related pages

- [Translation history](history.md) — the separate fullscreen reader.
- [Region picker](region-picker.md) — selecting the area the panel avoids.
- [Capture](capture.md) — the portal stream behind the overlay.
- [Configuration](configuration.md#overlay) — every overlay key and default.
