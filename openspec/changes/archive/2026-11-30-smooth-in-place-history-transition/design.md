# Design

## Context

See `proposal.md` for motivation. The current in-place flow is:

- `Pipeline::on_tick` runs about every 20 ms while capture is active and calls
  `refresh_panel`, which calls `refresh_in_place` in in-place mode.
- `attach_in_place_previous` places the previous single-card phrase at
  `current.rect.y - previous.height - 8` and returns it already at the configured
  `previous_alpha`.
- `render_in_place_into` draws the previous card first and current blocks on top,
  using the static style alpha for the previous card.
- The overlay backend keeps only the newest submitted `InPlaceContent` and commits
  at most one buffer per compositor frame, with a 50 ms fallback.

`linger_ms` and `previous_alpha` already exist and remain the only controls. No new
settings are introduced.

## Goals / Non-Goals

**Goals:**

- Make the previous phrase move continuously into its history slot over a fixed
  transition, with the eye following the old line while the new line appears.
- Keep the new card visible beneath the old card during the move, so the transition
  is a reveal rather than a cut.
- Reuse the existing pipeline tick and overlay coalescing instead of adding a timer
  or a second animation loop.
- Never overlap two history transitions.

**Non-Goals:**

- No animation for multi-block content or menu panels.
- No change to panel mode, OCR, translation scheduling, `min_visible_ms`, or
  `linger_ms` semantics.
- No fade-out when the previous phrase expires; it disappears at the existing
  linger deadline.
- No new configuration field, settings control, or persisted state.
- No easing library or new dependency.

## Decisions

1. **Drive frames from the pipeline tick.** `refresh_panel` already runs on every
   tick, so `refresh_in_place` can rebuild the previous card at the current progress
   and submit it as a normal `ShowInPlace` action. An overlay-side timer would need
   its own clock and copy of the OCR state; it would also keep running while the
   pipeline is paused or no content exists.

2. **Carry the previous card's opacity in `InPlaceContent`.** The renderer needs a
   per-frame absolute opacity, not the fixed style value. `InPlaceContent` gets an
   optional `previous_alpha` (`None` keeps using `OverlayStyle::previous_alpha` for
   existing callers). The pipeline computes the fade; the overlay stays a renderer.

3. **Remember the transition, not just the final rectangle.** The pipeline stores
   the previous text, its start rectangle (the last displayed card), the target
   rectangle above the new card, the start time, the fixed duration (~240 ms), and
   the existing linger deadline. A helper returns the interpolated `(rect, alpha)`
   for a given `now_ms`; both tick frames and content refreshes use it, so a
   translation result arriving mid-transition does not snap the card.

4. **Interpolate all four rectangle fields with an ease-out curve.** Progress is
   clamped to `0..=1`, eased with `1 - (1 - t)^3`, and rounded to pixels. Alpha goes
   from `1.0` to `previous_alpha` over the same progress. Animating only `y` would
   leave the width/`x` snap at the end when the new card has a different box.

5. **Draw current blocks first, previous last.** At the start of the transition the
   old card is opaque and exactly over the new one, so it hides it. As it moves up,
   the new card is revealed underneath. At rest the two rectangles do not overlap
   (8 px gap), so the permanent draw order has no side effect. This avoids adding a
   render-order flag to core.

6. **Serialize transitions in `refresh_in_place`.** While a transition is running,
   the refresh path emits animation frames only while the current blocks are
   unchanged. If a new current card is ready, it waits until the current transition
   ends; then the normal path emits it and starts the next transition. At most one
   previous card moves at a time and the backlog is bounded by the ~240 ms
   transition. `in_place_visible_since_ms` is only reset when the current card
   changes, not by animation frames.

7. **Keep expiry unchanged.** `linger_ms == 0` still disables the previous phrase.
   When `now_ms >= until_ms`, the previous card is dropped and the current content
   is re-emitted without it. A fade-out is deliberately out of scope.

## Risks / Trade-offs

- **Full-region repaint at tick rate** → The in-place region is small and the
  overlay already coalesces to the newest content and one commit per compositor
  frame. If measurement shows load, frames can be skipped without changing the
  time-based progress; the transition still ends on schedule.
- **Text re-fitting while the card changes height** → Height is usually constant,
  and the interpolation rounds to whole pixels. Tests cover a fixed-height chain;
  a height change is accepted as a resize during the move.
- **Fast chains with `min_visible_ms = 0`** → Each line waits at most one
  transition, so the overlay can lag behind the game instead of teleporting. This
  trades latency for readable motion, matching the pacing goal.
- **Very short `linger_ms`** → A linger shorter than the transition still ends the
  previous card at its normal deadline; the transition is clamped by the deadline
  rather than extending the display time.
- **Animation when the previous opacity is zero** → The card is invisible for the
  whole transition; this is equivalent to the feature being off.

## Migration Plan

None. No persisted values, configuration keys, protocol fields, or public CLI
behavior change. Reverting the change restores the previous instantaneous
placement.

## Open Questions

None.
