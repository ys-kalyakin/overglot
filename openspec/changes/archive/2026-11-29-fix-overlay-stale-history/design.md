# Design

## Context

See `proposal.md` for the symptoms and motivation. The implementation constraints that shape this fix:

- `overglot-overlay` renders a panel into `PanelScratch`, which keeps the last pixmap, the background, the layout, and per-slot fingerprints. `render_panel_into` reports damage relative to the **previous rendered panel**.
- `BufferRing` keeps up to three `wl_shm` buffers and marks a buffer `valid` after a commit. `acquire` returns `reused = valid[index]`, meaning only that the buffer holds *some* complete panel, not the panel that immediately precedes the current one.
- `draw` copies only `RenderDamage::Slots` into a reused buffer. If that buffer is from an older update, slots outside the current damage retain old pixels.
- `hide` makes the attached buffer transparent and invalidates buffer validity, but `PanelScratch` still contains the last panel. A later `show` with identical content produces empty damage and `draw` returns without repainting the transparent surface.
- The pipeline has `visible: VecDeque<u64>` and `Line.visible_since_ms`, but no immutable "already displayed" marker. `remove_line` removes a line from `lines` and `display_queue` but not from `visible`.

## Goals / Non-Goals

**Goals:**

- Every committed overlay frame is visually equivalent to a full redraw of the accepted panel, including when a shared-memory buffer is reused.
- Hiding and showing the same panel always repaints it.
- A line that has entered the visible history owns exactly one slot, is never silently re-enqueued, and is never duplicated by queue, duplicate, or growth handling.
- A visible pending line keeps its placeholder until a translation or failure marker replaces it.
- Preserve incremental rendering when it is safe; do not make every update a full copy.

**Non-Goals:**

- Changing overlay placement, typography, wrapping, or the maximum-panel geometry.
- Changing OCR heuristics, translation prompting, cache keys, or provider behavior.
- Adding a timeout that hides a pending line without a translation or failure marker; the existing pending-lifecycle policy stays.
- Fixing fractional-scale rendering or multi-monitor placement.

## Decisions

### 1. Version the rendered panel content and gate incremental buffer copies

`PanelScratch` gains a content version that advances only when the rendered panel actually changes (a full render or at least one dirty slot). `PanelRender` reports the new content version and the previous content version. `PanelScratch` continues to compute damage relative to its previous panel.

`BufferRing` stores the content version written into each buffer instead of a bare `valid` flag. On acquire, the backend classifies the copy:

- **No copy** when the buffer already holds the current content version (for example, an unchanged panel).
- **Incremental copy** only when the buffer holds the immediately previous content version. In that case the scratch damage exactly describes the delta from that buffer.
- **Full copy** in every other case, including a buffer from two or more updates ago, a newly allocated buffer, a size change, or a buffer invalidated by hide.

This preserves the existing fast path when the compositor releases the previous buffer quickly, while making the slow path correct. The alternative — always copying the full panel — is simpler but discards the incremental-rendering optimization documented in `docs/overlay.md`. Per-buffer slot fingerprints would allow more incremental cases, but add a larger public scratch API and more state for a path that is not currently a performance bottleneck.

### 2. Make hide force the next show to repaint

`hide` keeps the surface transparent but sets a "needs repaint" condition in addition to invalidating buffer validity. The next `show` must not take the empty-damage early return: it performs a full copy of the accepted panel even when the content version equals the panel shown before the hide. This can be implemented by setting the existing `force_full` flag on hide and letting the existing empty-damage guard consult it, or by invalidating the scratch content version. The first option is smaller; the design keeps the guard in one place so a future hide path cannot bypass it.

### 3. Add an explicit displayed marker to pipeline lines

`Line` gains a `displayed` boolean (or equivalent monotonic display generation). It is set exactly when `pump_display` pushes the sequence into `visible`, not when a translation arrives. Consequences:

- `enqueue_display` rejects a line that is already `displayed`, in addition to checking `visible`/`display_queue` membership.
- `pump_display` skips a queued sequence whose line is missing or already displayed; it never pushes the same sequence twice.
- Growth updates the same `Line` and keeps `displayed = true`; growth does not create a second history entry.
- `remove_line` removes the sequence from `visible` as well as `lines` and `display_queue`, so an evicted or dropped line cannot leave a ghost slot that blocks capacity or appears in `panel_content`.
- `panel_content` builds entries only from visible lines that are marked displayed; a missing or inconsistent visible entry is ignored rather than rendered from an arbitrary old line.

The explicit marker is preferable to deriving display state from `visible_since_ms`: timestamps are also used for minimum-visible-time calculations and can be absent for a queued line, while the marker directly answers "has this line ever entered the panel?". This also gives the pipeline a single invariant to test after every queue and eviction path.

### 4. Keep pending-line ownership in the existing display lifecycle

No new line state is needed. A stable pending line is already enqueued for display, and `pump_display` already refuses to evict a pending oldest line. The fix reinforces the invariant:

- Display-queue overflow only drops lines that have not entered `visible`; the `displayed` check makes that explicit.
- Linger expiry and `clear_dialogue` may remove history only when no visible or queued line is pending.
- A translation or failure fills the same visible line and slot; it does not remove and re-add the line, so the displayed marker and panel order stay stable.

This directly prevents a placeholder-only panel from being emitted and then dropped as a transient line.

### 5. Test at the failure boundaries

- Pure buffer-copy selection tests: current version, immediate predecessor, two-updates-old, newly allocated, size change, hide invalidation.
- A scratch test that renders panel A, then B, then C into buffers with controlled availability and asserts the resulting buffer content equals a full render of C, not a mix of C and A.
- A hide/show test with identical panel content that asserts a draw is attempted and the buffer is repainted.
- Pipeline tests for a displayed line being evicted and not re-enqueued, a displayed pending line surviving linger until failure/translation, a translation replacing a placeholder in place, and `remove_line` freeing visible capacity.
- A duplicate-row regression test that applies several panel updates through the overlay update path and asserts no adjacent equal rows and no row from an older panel.

## Risks / Trade-offs

- **More full copies when the previous buffer is still held by the compositor** → Keep the ring at three buffers and prefer the immediate-predecessor buffer when it is writable; measure the copy path with the existing overlay benchmark before accepting the change.
- **Content-version bookkeeping drifting from actual pixels** → Advance the version in the same function that mutates the scratch pixmap, and make all other paths (hide, size change, style change) force a full copy.
- **A missed `displayed` assignment leaves a line re-enqueueable** → Set the marker only in `pump_display`, add a debug assertion that a visible sequence is displayed, and cover the queue/eviction/overflow paths with tests.
- **A pending line can remain forever if its translation never resolves** → This is the existing intended policy and is outside this fix; the panel stays visible rather than silently disappearing. A future bounded-placeholder policy would need its own spec change.
- **Performance regression in the worst case** → Incremental rendering is an optimization, not a correctness contract; the benchmark table in `docs/overlay.md` is updated only if measured numbers change materially.

## Migration Plan

No data migration or configuration change is required. The fix is backward-compatible at the crate boundary: `PanelScratch`/`PanelRender` gain private state, and the pipeline line table gains an internal marker. Existing panels render with the same layout; only the copy path and history bookkeeping change. Rollback is a normal revert of the change.

## Open Questions

None. The behavior contracts are fixed by the deltas in `specs/subtitle-overlay/spec.md` and `specs/auto-translation-pipeline/spec.md`.
