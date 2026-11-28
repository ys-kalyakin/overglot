# Design

## Context

See `proposal.md` for motivation. The current overlay path is a dedicated
Wayland thread (`overglot-overlay/src/backend.rs`) driven by a `calloop` loop.
`OverlayHandle::show` sends a `Command::Show` and blocks until the thread has
shaped every visible slot, rasterized the whole panel, copied it into a new
`wl_shm` buffer, and committed the surface. The runtime that calls `show` also
pumps capture, OCR, translation, tray, and status work every 20 ms.

The panel width is fixed by `max_width_px`; the height changes only when the
number of populated slots or wrapped lines changes. The overlay style is fixed
for a surface lifetime: a settings change recreates the surface today, which
this change leaves in place. `TextRenderer` already owns a long-lived
`FontSystem` and `SwashCache` for the surface.

The relevant contracts are in `openspec/specs/subtitle-overlay/spec.md` and
`openspec/specs/auto-translation-pipeline/spec.md`; this design preserves all
existing rendering, placement, lifecycle, and dialogue behavior.

## Goals / Non-Goals

**Goals:**

- Decouple panel production from rendering so capture/OCR/translation never
  wait for an overlay draw.
- Render only the newest panel when updates arrive faster than the compositor.
- Avoid re-shaping unchanged entries and avoid re-rasterizing unchanged slots.
- Reuse shared-memory buffers and report only the pixels that changed.
- Preserve the rendered result pixel-for-pixel and keep hide/destroy ordering.
- Make render duration and superseded updates observable in diagnostics.

**Non-Goals:**

- Visual changes, new style fields, positioning, settings UX, prewarm, live
  surface reconfiguration, fractional scaling, hotkeys, or bilingual output.
- Changing translation, OCR, or cache behavior. The minimum-visible pacing
  correction only makes the existing auto-mode requirement hold when the
  visible history has free capacity.
- GPU rendering, new compositor protocols, or cross-process IPC.
- Changing the panel geometry model or placement rules.

## Decisions

### 1. Latest-wins mailbox for content, ordered channel for control

Content updates use a shared slot plus a `calloop::ping::Ping`:

- `show` replaces the slot with the newest `PanelContent` and pings the loop,
  then returns after acceptance; it does not wait for a render.
- The ping handler takes the newest panel and renders it. Replacing a slot that
  has not been rendered yet counts one superseded update. The ping is a single
  wakeup, so a burst naturally collapses to the latest panel.
- `hide` and `destroy` first clear the pending slot (counting any discarded
  show), then use the existing ordered command channel. `hide` waits for its
  acknowledgement and `destroy` joins the thread, so the surface cannot outlive
  the caller or be shown after a hide.
- An invalidation epoch is bumped by hide/destroy. A render checks it before
  attaching its buffer; if it changed, the buffer is dropped instead of shown.

Alternatives considered: a bounded `Show` queue preserves order but renders
stale text; a synchronous reply preserves error reporting but blocks the
caller; a thread per update removes blocking but adds contention and Wayland
connection churn. The mailbox is the smallest change that provides latest-wins
semantics.

### 2. Asynchronous overlay events

The overlay thread sends events over an `mpsc` channel owned by the handle:

```text
OverlayEvent::Rendered { duration_ms }
OverlayEvent::Superseded { count }
OverlayEvent::Failed(OverlayError)
```

`OverlayHandle` gains a default `poll_event() -> Option<OverlayEvent>` so the
existing test fake and other implementors keep compiling. The runtime drains
events in its existing 20 ms service poll:

- `Rendered` updates the overlay render diagnostic and is logged at debug.
- `Superseded` increments the coalesced-update diagnostic.
- `Failed` drops the handle and reports the error through the existing
  `set_error` path. The next panel recreates the surface, matching today's
  recovery behavior.

A disconnected event channel or a finished join handle is treated as an
unavailable overlay on the next `show`; it is never silently ignored.

### 3. Incremental rendering inside `TextRenderer`

Keep the public `RenderedOverlay`/`render_panel` API for the settings preview,
picker banner, and tests, and add an internal `render_panel_into` path used by
the backend:

- A `PanelScratch` owns the background pixmap, the current panel pixmap, the
  previous slot fingerprints, and the current layout.
- The background pixmap is rebuilt only when width, height, background color,
  corner radius, padding, or output scale changes.
- Shaped layouts are cached by text with an LRU bound (32 entries), invalidated
  when the font family, font size, available width, or slot line limit changes.
  A cached shape stores the shaped `Buffer`, line count, and text width; the
  entry kind and alpha are applied at draw time and are not part of the shape.
- Each update compares visible `(text, kind, placeholder)` fingerprints per
  slot. Only changed slots are cleared back to the cached background and
  redrawn. A change in height, width, style, or slot order triggers a full
  redraw.
- The render result reports `Damage::Full` or the dirty slot indices alongside
  width, height, lines, and text width. Alpha, placeholder mode, and
  current/previous role changes mark their slot dirty.

The full `render_panel` wrapper renders into a fresh scratch, so preview output
is identical to the backend output and existing tests keep working.

### 4. Buffer reuse and damage-only commits

The backend keeps a small ring of `wl_shm` buffers per panel size:

- A cached buffer is reused only when `Buffer::canvas(&mut pool)` reports it
  writable, which means the compositor has released it. Otherwise a new buffer
  is allocated from the `SlotPool`.
- On reuse, copy only the damaged slot rectangles into the canvas and report
  those same rectangles as damage. On a new buffer, copy the full scratch and
  damage the full surface.
- A geometry or style change forces a full copy and full damage.
- Request a `wl_surface.frame` callback after each commit. While a frame is
  outstanding, store only the newest pending panel and render/commit on the
  callback. The first update on an idle surface renders immediately; hide
  bypasses frame pacing so the overlay disappears without waiting. Frame
  callbacks are advisory: if none arrives within 50 ms, the pending panel is
  committed on the next update anyway. Compositors may withhold callbacks
  while the screen is static, and blocking on one can freeze the overlay.

Alternatives considered: keeping the current allocate-and-copy-everything path
is correct but leaves the bandwidth cost; explicit `wl_buffer.release`
bookkeeping is unnecessary because the `SlotPool` canvas check already reports
released buffers; full-surface damage on every commit is simpler but defeats
the purpose of slot-level caching.

### 5. Diagnostics plumbing

Add overlay gauges to `Diagnostics`:

- `overlay_renders`
- `overlay_last_render_ms`
- `overlay_superseded_updates`

The runtime converts `OverlayEvent`s into a new `PipelineEvent::OverlayStats`
variant when a pipeline is active, so the values live with the other pipeline
diagnostics, tray status, and logs. No visible settings UI is added; the
values are available to diagnostics and `tracing`.

### 6. No content identity change

`PanelContent` stays as it is. The renderer derives cache keys from the visible
text and compares per-slot fingerprints, so the pipeline does not need to carry
revision numbers or cache identities.

### 7. Minimum-visible pacing correction (live validation)

The live validation exposed a pre-existing pacing gap: `min_visible_ms` was
enforced only when the visible history was full and the oldest line was being
evicted. With free history slots, a new line entered as soon as it was
recognized, demoting a current line before its translation arrived and then
pushing that translation into a dim previous slot. `pump_display` now also
gates admitting queued lines while the current line is pending or has not been
visible for the configured minimum. A pending current line keeps the slot until
its translation arrives; the visible clock is `max(visible_since, ready_since)`,
so a translation that became ready while queued still receives its full visible
time after it enters the history. Manual mode and `min_visible_ms = 0` are
unchanged. This aligns the implementation with the existing
`auto-translation-pipeline` requirement rather than adding a new overlay
behavior.

## Risks / Trade-offs

- **Incremental rendering drifts from full rendering** -> golden-pixel tests
  compare the full path and the incremental path for representative panels
  (history, pending placeholder, wrapped and truncated text, style changes).
  Any geometry or style change forces a full redraw.
- **Reusing a buffer the compositor still reads** -> only reuse when the
  `SlotPool` reports the slot writable; otherwise allocate. The ring stays
  small.
- **Frame pacing adds one refresh of latency** -> the idle path commits
  immediately; pacing applies only while a frame is already in flight. Hide is
  never delayed by a frame callback.
- **Asynchronous failures can be missed** -> the runtime polls events every
  loop, drains them on hide/destroy, and treats a finished thread or closed
  channel as unavailable on the next show.
- **Cache memory grows with streaming prefixes** -> shaped entries are bounded
  by a small LRU; the background cache holds one pixmap. Long streaming lines
  replace old prefixes rather than accumulating.
- **A panic in the render thread leaves a stale handle** -> `show` checks the
  join state/event channel and reports `Unavailable`; the next panel recreates
  the surface.
- **Diagnostics names and units become part of the public status surface** ->
  document milliseconds and cumulative counts in `docs/overlay.md` and
  `docs/performance.md`.
- **Style changes still recreate the surface** -> unchanged by design; a
  follow-up change can add live reconfiguration once the renderer is cheap.

## Migration Plan

- Internal crate change only; no configuration, on-disk data, or protocol
  migration. Existing `OverlayStyle`, `PanelContent`, and placement behavior
  are untouched.
- Rollout order: add the renderer cache and incremental path with golden tests,
  then the mailbox/event API, then buffer reuse and frame pacing, then runtime
  diagnostics. Each stage leaves the old path available until its tests pass.
- Rollback is a code revert; no persisted state is written by this change.

## Open Questions

- Whether the final ARGB swizzle copy is worth replacing with direct BGRA
  rendering should be decided by the benchmark added in this change. It does
  not affect the specs or the task breakdown; if the copy dominates, it becomes
  a follow-up.
- The exact LRU size and frame-pacing policy (commit every refresh versus every
  other refresh) can be tuned from benchmark data without changing observable
  behavior.
