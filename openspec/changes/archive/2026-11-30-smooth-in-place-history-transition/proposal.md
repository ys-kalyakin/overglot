# Proposal

## Why

In in-place mode the previous phrase is moved into its history slot in a single frame: the old card disappears from the OCR position while an already-dimmed copy appears above the new card. With two texts changing at once the eye cannot tell which line to read, so fast dialogue feels like it skips. The move should guide the eye instead of teleporting the text.

## What Changes

- Animate the previous single-card phrase from its last on-screen rectangle to the history rectangle above the current card over a fixed ~240 ms ease-out transition.
- Fade the moving card from fully opaque to the configured `previous_alpha` while it moves, so it starts as the line the user was reading and ends as dimmed history.
- Draw the current translated card first and the moving previous card on top during the transition, so the new line is revealed underneath the old one instead of appearing in a hard cut.
- Keep the transition non-interactive and frame-paced: drive intermediate frames from the existing pipeline tick, coalesce them in the overlay, and never let two history transitions overlap. If a new line becomes ready mid-transition, show it after the transition completes.
- Keep the agreed behavior fixed: no new configuration field or settings control. `previous_alpha` still controls the final dimming and `linger_ms` still controls how long the phrase remains.
- Update the in-place mode documentation and tests to describe the animated transition.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `subtitle-overlay`: the in-place previous-phrase behavior changes from an instantaneous reposition to an animated slide-and-fade transition, including how overlapping cards are drawn and how rapid new lines are deferred.

## Impact

- `overglot-core`: `InPlaceContent` carries the previous card's opacity for the animated frames; default remains the style value.
- `overglot-overlay`: in-place rendering draws current blocks before the previous card and honors the per-content opacity.
- `overglot-app`: pipeline in-place state computes and emits transition frames from `on_tick`, defers new current content until the transition ends, and keeps `previous_alpha`/`linger_ms` semantics.
- Tests: pipeline and layout tests around previous-phrase timing and draw order; no settings, config schema, or UI changes.
- Docs: `docs/pipeline.md` and the in-place sections that describe the previous phrase.
