# Proposal

## Why

In games whose dialogue advances on its own, the current single-line overlay cannot keep up: it is sized and positioned anew for every translation, hides the previous line as soon as new source text appears, and discards translations that complete after the source line changes. The result is a strip that jumps between positions, lags behind the scene, and permanently loses phrases when OCR is faster than DeepSeek. Players also have no way to tell the application whether a game waits for their input or advances automatically, so one pacing policy is forced onto both.

## What Changes

- Replace the variable-size translation strip with a fixed dialogue panel that reserves visible slots for the current and previous lines. Panel width, height, and anchor are computed once from configuration; per-line content never resizes or repositions the surface.
- Reserve a slot as soon as OCR recognizes a stable line, before its translation exists. The slot shows a configurable placeholder (dimmed source text by default) until the translation fills the same slot.
- Add an explicit user setting, `advance_mode`, with two values:
  - `manual`: the game waits for the player; the panel does not auto-scroll, pending translations may stay on screen indefinitely, and minimum display time is not forced.
  - `auto`: the game advances on its own; the panel keeps a bounded queue, enforces a minimum visible time per translation, and may lag behind the game. It never silently drops a recognized phrase; a bounded queue reports overflow and records any drop in diagnostics.
- Allow up to a configurable number of concurrent DeepSeek requests. Pending lines are queued and translated in parallel while the provider is slower than OCR.
- Keep completed translations even when their source line has already changed or disappeared: cache them and display them in the reserved slot instead of discarding them. Cancel only a translation of the same line that is still growing, or all work on pause/shutdown.
- Fix new-line detection so short but genuinely different lines are not mistaken for OCR jitter, and a typewriter line with OCR noise in its prefix is still treated as growth.
- Add minimum visible time and queue diagnostics for the auto mode, and surface pending/displayed/dropped counts in diagnostics.
- **BREAKING**: overlay content is now a structured panel (slots, states, placeholders) rather than a single string. Existing appearance settings gain fixed-panel semantics, and the stale-display policy changes from "hide immediately" to "keep history".

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `subtitle-overlay`: the overlay becomes a fixed dialogue panel with reserved slots, history, stable geometry, and a new show/hide lifecycle.
- `auto-translation-pipeline`: explicit manual/auto pacing, slot reservation at recognition, minimum display time, no discard of late translations, and stricter new-line detection.
- `translation`: concurrent provider requests with ordered slots, retention and caching of late results, and per-line cancellation.
- `app-settings`: explicit `advance_mode` selection plus fixed-panel appearance, history, placeholder, and concurrency settings.

## Impact

- `overglot-core`: overlay content model and style fields; pipeline-visible domain types.
- `overglot-overlay`: fixed panel layout, slot rendering, placeholder and dimmed-history styling, stable placement computed once.
- `overglot-app`: pipeline state machine, display queue, translation service concurrency, runtime wiring, settings UI.
- `overglot-translation`: concurrent request tracking, per-generation cancellation, cache acceptance of late but valid results.
- `overglot-settings`: config schema and validation for `advance_mode`, history slots, minimum visible time, placeholder, and max in-flight requests.
- Tests and docs: overlay layout/placement, pipeline pacing and queue, parallel translation ordering, config, `docs/pipeline.md`, `docs/overlay.md`, `docs/settings.md`, README.
- Runtime cost: bounded additional translated lines and concurrent HTTP requests; no new image processing or external dependencies.
