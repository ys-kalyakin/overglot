# Proposal

## Why

In-place cards are sized to the recognized OCR block, so a translation that is
longer than its source is wrapped, shrunk to the legibility floor, and finally
ellipsized. When the source block is short, a complete translation can end up
as `Девушка с короткими волос…` even though the transparent overlay surface has
plenty of unused room around the card. The user cannot read the missing text
without switching to panel mode.

## What Changes

- A current in-place translation card that would otherwise be ellipsized SHALL
  grow to fit its full text inside the captured OCR region instead of clipping
  it.
- Growth happens in both directions: the card first widens around the source
  block's center, then becomes taller. The card stays inside the OCR region
  surface; if the grown card would leave the region, it is shifted so it remains
  fully visible.
- The existing shrink-to-floor behavior stays as the compact fallback. Growth is
  attempted when the text still does not fit at the floor size; ellipsis remains
  only for the case where the whole OCR region cannot contain the text.
- The fading previous phrase keeps its existing transition rectangle and fit so
  it cannot expand over the current card.
- Update the English and Russian overlay guide, which currently documents that
  an overflowing in-place translation is ellipsized.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `subtitle-overlay`: **In-place block rendering** grows a current card to fit
  the full translation within the OCR region before falling back to ellipsis,
  while still keeping every card inside the output.

## Impact

- `crates/overglot-overlay/src/layout.rs`: in-place card measurement, card
  rectangle expansion, background and text placement, and renderer tests.
- `docs/book/en/src/overlay.md` and `docs/book/ru/src/overlay.md`: describe card
  growth and the remaining region-bound limit.
- `README.md` and `README.ru.md`: only if their in-place description mentions
  the old shrink-and-ellipsize behavior.
- No configuration format, profile, pipeline, or public API changes.
