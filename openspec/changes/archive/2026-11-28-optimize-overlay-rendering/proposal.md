# Proposal

## Why

The overlay is re-rendered in full on every content update. During a streamed
translation it re-shapes every visible slot, allocates a new pixmap and
shared-memory buffer, copies the full panel twice, and commits the whole
surface about every 50 ms. The show call is synchronous, so a slow or stuck
overlay thread can block the runtime that also pumps capture, OCR, and
translation for up to two seconds, and queued updates can display stale
content after a newer panel was already produced. On a 1x display the cost is
small, but it is unnecessary work on every streamed line and it scales with
the panel size at 2x and 4K.

## What Changes

- Replace per-update full rendering with a coalesced, latest-wins update path:
  content updates are accepted without waiting for the renderer, and only the
  newest panel is rendered; stale panels are discarded before shaping.
- Keep the capture/OCR/translation loop non-blocking while preserving error
  reporting: a render failure is surfaced through the existing pipeline status
  path instead of a synchronous return value. Hide and destroy still flush
  pending work so the surface cannot outlive the application.
- Cache shaped slot layouts and the panel background by style, width, and text;
  an update re-shapes only slots whose text changed.
- Reuse shared-memory buffers and report damage only for slots whose pixels
  changed; pace commits to the compositor and keep the first update immediate.
- Preserve the existing rendered result exactly: dynamic height, slot order,
  previous-line dimming, placeholders, truncation with an ellipsis, adjacent
  duplicate collapse, intentional line breaks, and font fallback SHALL remain
  unchanged.
- Add diagnostics for overlay render duration and for coalesced/dropped updates,
  and include them in the existing pipeline diagnostics and logging.
- Fix the minimum-visible pacing gap found during live validation: in auto mode
  the current line keeps its slot until its translation arrives and remains
  visible for the configured minimum, even when the visible history has free
  capacity.
- Keep hide/destroy ordering deterministic: a pending show is discarded on
  hide, and destroy completes before the process exits.

Out of scope: visual redesign, placement and positioning changes, settings UX,
prewarm and live reconfigure, fractional scaling, global hotkeys, bilingual
mode, and any change to translation or OCR behavior.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `subtitle-overlay`: overlay updates are coalesced to the newest panel and do
  not block the caller; the rendered result is unchanged; render timing and
  skipped-update counts are observable.
- `auto-translation-pipeline`: pipeline processing remains responsive when
  overlay rendering lags, and diagnostics include overlay render duration and
  coalesced/dropped update counts.

## Impact

- `overglot-overlay`: backend command and render loop, `TextRenderer` shaping
  cache, pixel-buffer reuse and damage calculation, render tests, and a
  benchmark example.
- `overglot-core`: `OverlayHandle` show semantics and any render-status type
  needed for asynchronous error reporting; `PanelContent` may need a content
  revision for cache identity.
- `overglot-app`: runtime overlay show path, pipeline status/action plumbing,
  diagnostics reporting, and runtime tests.
- Docs: `docs/overlay.md` and `docs/performance.md`; `docs/usage.md` only if the
  new diagnostics are user-visible.
- No configuration schema change, no visual change, and no new runtime
  dependency.
