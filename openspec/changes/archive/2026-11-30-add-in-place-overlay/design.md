# Design

## Context

See `proposal.md` for motivation. The current overlay is one layer-shell surface
whose geometry is derived from `OverlayPlacement` and whose content is a single
`PanelContent` with current, previous, and pending entries. That content model drives
the panel's history, pacing, placeholders, and rendering.

OCR already detects individual boxes, but `OcrOutcome` exposes only one assembled
string. The detector geometry is used internally for ordering and duplicate
suppression, then discarded. In-place rendering needs that geometry and per-block
translations, which do not fit the panel's content model.

The existing capture-exclusion path is conditional: the panel asks KWin to exclude the
overlay only when its maximum footprint can overlap the OCR region. In-place mode always
overlaps that region, so it must use the same exclusion path unconditionally.

## Goals / Non-Goals

**Goals:**

- Add a per-profile in-place mode without changing panel behavior or defaults.
- Preserve OCR block text, confidence, and frame-local rectangles through the result.
- Translate blocks independently, reuse unchanged translations, and bound requests.
- Render opaque cards at source positions on a transparent, click-through surface.
- Reuse the existing font, text color, and background color; no new appearance model.
- Keep OCR free of overlay feedback through mandatory capture exclusion.

**Non-Goals:**

- Background or font sampling from the captured frame; matching the game's exact
  typeface, weight, slant, or color spans.
- Grouping multi-line paragraphs into one card. MVP treats each physical line as a
  block; adjacent fragments on that line are merged.
- Vertical text, bubble detection, or manga layout.
- Per-block translation context or batching. MVP uses the existing request path with
  no previous-line context.
- Panel history, pending placeholders, minimum visible time, or history records in
  in-place mode.
- Partial/streamed block updates. A block appears when its translation is ready.

## Decisions

### 1. Mode is orthogonal to placement

Add `OverlayMode { Panel, InPlace }`, not a new `OverlayPlacement` value.
`OverlayPlacement` answers where a panel goes; `OverlayMode` answers what kind of
content is rendered. Panel mode keeps all current placement behavior, including
`below`, `above`, `overlay`, and `manual`. In-place mode ignores panel placement.

Alternative rejected: add `OverlayPlacement::InPlace`. It would make every placement
branch handle a content mode that has no panel geometry, and it would break the
meaning of existing profile position overrides.

### 2. Per-profile mode is separate from the optional position override

`Profile` gets an `overlay_mode: OverlayMode` field with default `Panel`. It is stored
in `[overlay]` as `mode = "panel"` or `mode = "in_place"`. Panel mode is omitted from
new TOML unless the profile also has a position override, so existing profiles keep
their shape. In-place mode is written even when the profile has no position override.

Setting or clearing the position override does not change the mode. This is why the
mode is not stored inside `Option<OverlayPosition>`: clearing a position must not
silently switch a menu game back to panel mode.

Parsing accepts an `[overlay]` table with only `mode`, only position fields, or both.
A profile without `mode` uses panel. An invalid mode falls back to panel and reports a
profile warning. The effective mode is applied on profile switch and launch; the
pipeline and overlay receive it as runtime configuration.

Alternative rejected: store mode in the global overlay config only. It would not be
per-profile, and switching games would require a global edit.

### 3. OCR exposes grouped blocks

Add a block type to `overglot-core`:

- text: the same normalized text used by the assembled result;
- confidence: the block's confidence;
- rectangle: x, y, width, height in captured-frame pixels.

`OcrOutcome::Text` gains a block list. `from_text` keeps an empty list for callers that
only have text; the OCR engine fills it from retained detections. The assembled text
continues to be built by the existing path, so panel mode and all its tests keep their
current behavior.

Block grouping is not identical to the current physical-line assembly. The current
assembly merges all boxes with a similar vertical position, which is correct for one
subtitle line but wrong for two menu labels on the same row. In-place blocks group
same-line boxes only when they are horizontally adjacent, using a gap threshold
derived from the median text height. Distant labels remain separate blocks. Adjacent
fragments of one label are merged into one rectangle.

Coordinates are normalized at the OCR boundary: if the detector ran on an upscaled
image, its coordinates are divided by the upscale factor before the block is exposed.
The result stays frame-local; screen mapping happens only in the overlay path.

Alternative rejected: expose raw detector boxes without grouping. A label split into
two boxes would produce two cards and two translations.

### 4. In-place mode has its own pipeline path

The panel pipeline is a state machine for slots, pending lines, history, pacing, and
minimum visible time. In-place mode does not need any of that. It uses a separate
branch keyed by the effective mode:

- On each OCR result, reconcile current blocks by normalized text and rectangle
  overlap. Reuse the translation of an unchanged block; keep the translation and update
  the rectangle when a block moves; create a new translation when text changes.
- Drop blocks that disappeared and discard their late results.
- Queue translation requests in reading order, bounded by `max_in_flight`; reuse the
  translation cache and in-memory results.
- Emit in-place content containing only blocks whose translations are ready.
- Do not emit `HistoryEvent`s, reserve display slots, or apply `min_visible_ms`.
- Hide the in-place overlay when no current blocks exist, and on pause, capture loss,
  profile switch, or exit.

The in-place branch needs a block-origin translation tag so a result can be matched to
its block without pretending it is a panel line. It shares the existing translation
service, engine chain, cache, and cancellation mechanics.

Alternative rejected: encode blocks as synthetic `Line` values in the panel state
machine. They would inherit slot ordering, history, placeholders, and pacing that the
mode explicitly does not want.

### 5. Per-block requests, no previous-line context

Each ready block is translated as its own request. The existing instruction engines
still receive game notes and the configured style, but in-place MVP sends no
previous-line context: menu labels are not a dialogue sequence, and context would make
results order-dependent. Cache keys continue to include text, language pair, style,
engine chain, and notes.

Alternative rejected: send all blocks in one request with a numbered format. Plain-text
engines cannot preserve the mapping reliably, and a malformed response would corrupt
every card.

The known cost is request volume. A menu with twenty labels can require up to twenty
translations. `max_in_flight`, cache hits, duplicate-text suppression, and unchanged
block reuse bound the cost; batching remains a future improvement.

### 6. Region-sized transparent surface with opaque cards

Add an `InPlaceContent` type containing ordered blocks with translated text and source
rectangles. The overlay backend gains an in-place path that:

- creates a layer-shell surface exactly over the OCR region, anchored top-left with
  margins matching the region;
- leaves the surface transparent outside cards;
- maps frame-local block rectangles to surface-local logical coordinates using the
  output scale factor already used by the panel;
- draws a fully opaque background rectangle per block, using the configured background
  RGB with alpha forced opaque, and square corners so the source glyphs are covered;
- draws translated text with the configured font family, size, and text color;
- wraps at the block width, then shrinks the font down to a legibility floor, then
  ellipsizes if the text still does not fit;
- clamps cards to the output bounds;
- keeps the surface click-through and non-focusable.

A block without a ready translation is not drawn. Its source text remains visible,
which is preferable to showing a placeholder or an empty opaque rectangle.

Alternative rejected: render a full-output transparent surface and draw absolute
coordinates. It works, but it creates a larger surface and a larger capture-exclusion
area than necessary.

### 7. Capture exclusion is mandatory in in-place mode

Because the surface covers the OCR region, the runtime requires KWin capture exclusion
before the first in-place buffer is attached, using the existing two-step exclusion
gate. If exclusion cannot be established, in-place content is not shown over the
region; the runtime reports an actionable error and leaves capture, OCR, and
translation running. It does not silently switch to panel mode. The user can choose
panel placement below or above the region.

If exclusion is lost while cards are visible, the overlay is hidden before the next OCR
sample. This preserves the existing no-feedback guarantee.

### 8. Settings reuse the overlay page, with a mode switch

The Overlay page gains a per-profile `Panel` / `In place` selector. Selecting a mode
edits the active profile and triggers the same auto-save path as other settings.
Panel-only controls (placement, gap, manual coordinates, history slots, slot lines,
previous dimming, pending placeholder) are disabled or marked unavailable in in-place
mode instead of being hidden, so users can see why they do not apply.

The live preview renders a mock scene with opaque blocks in in-place mode. It does not
capture the screen and does not show panel history or placement guides. The existing
font, color, and background controls remain global and update both previews.

### 9. Failure behavior

- OCR text without block geometry: panel mode still works; in-place mode shows nothing
  and reports a diagnostic. No positions are synthesized.
- Invalid profile mode: panel mode, warning, no startup failure.
- Capture exclusion unavailable: no in-place cards, actionable error.
- Translation failure: no card for that block; original remains visible; error is
  counted in diagnostics.
- No blocks or all filtered: in-place overlay hidden; pipeline keeps watching.
- Profile switch: old cards are cleared before new content; a mode change recreates the
  overlay surface with the new geometry.

## Risks / Trade-offs

- **Request volume** → bounded concurrency, cache reuse, duplicate suppression, and
  unchanged-block reuse. A large menu may still translate progressively; document it.
- **OCR fragmentation** → horizontal-gap grouping and duplicate suppression. A badly
  split label can still become two cards; this is a quality issue, not a correctness
  failure.
- **Block jitter** → match by text and overlap, and update rectangles only for retained
  blocks. Some movement between frames is expected; no smoothing in MVP.
- **Long translations** → wrap, shrink to a floor, then ellipsize. Very small cards may
  still be hard to read; the user can enlarge the OCR region or use panel mode.
- **Capture exclusion unavailable** → in-place mode cannot be used safely. The error
  must be visible, and panel placement remains the fallback chosen by the user.
- **No context** → short labels may translate less naturally than dialogue. Game notes
  and style still apply; context is a future enhancement.
- **Multi-line paragraphs** → each physical line becomes a separate card in MVP. A
  two-line sentence may read as two blocks; paragraph grouping is deferred.
- **Coordinate scaling** → OCR frames are physical pixels while the overlay is logical.
  Use the output scale factor consistently; fractional scaling retains the existing
  integer-scale limitation.
- **History expectations** → in-place dialogue is absent from the history reader by
  design. Document that panel mode is the history-bearing mode.

## Migration Plan

1. Add the mode field with a default of panel. Existing profiles parse unchanged and
   use panel.
2. Accept `[overlay]` tables with mode only, position only, or both. Profiles with no
   mode remain panel; no bulk rewrite is required.
3. Write mode only when it is in-place, or when a position override already writes the
   `[overlay]` table. This keeps panel profiles byte-stable where possible.
4. On rollback, older binaries ignore the new `mode` key and continue using the
   position/panel path; users can remove the key or select panel.
5. Profile switch and launch apply the mode atomically with the rest of the profile.
   Duplicate copies the mode; rename preserves it; clearing the position override leaves
   the mode unchanged.

## Open Questions

- Whether to group multi-line paragraphs into one card after MVP.
- Whether to add optional background/font sampling after MVP.

Both are deferred enhancements and do not change the current specs or task breakdown.
