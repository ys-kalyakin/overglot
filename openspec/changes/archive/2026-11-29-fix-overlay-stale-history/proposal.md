# Proposal

## Why

The overlay can display a dialogue row that should already be gone, repeat the same row twice, or show only a dots placeholder and then disappear without the translation. These are not cosmetic glitches: they make the panel untrustworthy during play. The overlay currently reuses shared-memory buffers that may hold a much older panel while copying only the newest panel's dirty slots, and the dialogue history has no explicit record that a line was already displayed and must not return.

## What Changes

- Add an explicit displayed state to every dialogue line. A line that has entered the visible history is marked as displayed; it keeps its slot until eviction, pause, or reset, and can never be re-enqueued or re-shown from the display queue, duplicate handling, or growth handling.
- Make eviction and visible-history ownership explicit: removing a line also removes its visible slot, and a pending visible line is always resolved in place by its translation or failure marker before the panel hides.
- Make overlay buffer reuse content-safe. A reused `wl_shm` buffer will receive a full panel copy unless it contains the immediately previous committed panel; a buffer from an older update must never contribute stale slots to the visible frame.
- Invalidate the overlay's reusable render/scratch state on hide so showing the same panel again repaints the surface instead of leaving the cleared buffer attached.
- Add regression coverage for stale rows, repeated rows, placeholder-only panels, hide/show with identical content, and buffer-ring reuse across updates.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `subtitle-overlay`: commits must be visually equivalent to a full redraw of the accepted panel regardless of which buffer is reused, and a show after hide must repaint even when the panel content is unchanged.
- `auto-translation-pipeline`: visible dialogue lines gain an explicit displayed history identity, and a line that has entered the panel is never silently re-added, duplicated, or removed while pending.
- `subtitle-ocr`: long natural English dialogue lines must not be classified as degenerate repetition merely because they use a small alphabet.
- `translation`: a provider response that echoes previous-line context must not be displayed as the new line's translation, including while it streams.

## Impact

- `crates/overglot-overlay/src/backend.rs` buffer ring, commit path, hide path, and backend tests.
- `crates/overglot-overlay/src/layout.rs` scratch/damage API needed to make reuse safe.
- `crates/overglot-app/src/pipeline/state.rs` line lifecycle, display queue, eviction, panel construction, and pipeline tests.
- `docs/overlay.md` and `docs/pipeline.md` to document the corrected commit and history invariants.
