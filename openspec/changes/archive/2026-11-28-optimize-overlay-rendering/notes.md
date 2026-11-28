# Verification Notes

## Automated checks (2026-11-27)

- `cargo fmt --all -- --check`: passed.
- `cargo check --workspace`: passed.
- `cargo test --workspace`: 544 passed, 0 failed.
- `cargo clippy --workspace --all-targets`: no warnings.
- `openspec validate optimize-overlay-rendering --strict`: valid.
- Render benchmark (release): recorded in `docs/performance.md`.

## Live finding: dimmed and skipped lines (2026-11-27)

The first live run after the initial restart showed most current lines dimmed
and dialogue phrases apparently skipped. The final translations themselves were
correct; the cause was a pre-existing pipeline pacing gap:

- `min_visible_ms` was enforced only when the visible history was full and the
  oldest line was evicted.
- While history slots were free, a new line entered immediately, demoting the
  current line before its translation arrived. The translation then filled a
  dim previous slot, so many lines never appeared highlighted.
- The visible clock also used `ready_since` instead of the later of the visible
  and ready timestamps, so a line translated while queued could lose its
  visible time.

Fix: `pump_display` now holds queued lines while the current line is still
pending or has not been visible for `min_visible_ms`, using
`max(visible_since, ready_since)`. A pending current line therefore stays in
the current slot until its translation arrives and highlights it; only then can
the history advance. Manual mode and `min_visible_ms = 0` are unchanged.
Regression tests:
`auto_mode_keeps_the_current_translation_during_the_minimum_visible_time`,
`auto_mode_waits_for_a_pending_translation_before_advancing`, and the existing
eviction/manual pacing tests. The app was rebuilt and restarted with the fix.

## Live finding: overlay froze for 15 seconds (2026-11-27)

The commit-level log showed a 15-second gap with no `overlay committed panel`
while the pipeline kept accepting new panels. The cause was the hard
`wl_surface.frame` gate: KWin did not deliver a frame callback while the game
screen was static, so every subsequent draw deferred and the overlay stayed on
an older panel. Once the screen changed, a batch of queued panels appeared at
once; long lines that should have appeared during the gap looked skipped.

Fix: frame callbacks are advisory. A deferred commit is allowed after 50 ms
without a callback, and the next accepted panel commits immediately. This
keeps one-commit-per-frame pacing during normal playback without freezing when
the compositor withholds callbacks. Added a pacer timeout test; the app was
rebuilt and restarted with the fix (commit-level panel logging is still enabled
for the final validation run).

## Live KDE smoke test (2026-11-27)

`cargo run --release -p overglot-overlay --example overlay-demo -- HDMI-A-1`
created the layer surface on the KDE Plasma Wayland session, showed one-slot,
two-slot, and maximum-height panels, then hid and destroyed the surface without
errors or an orphan surface.

This covers surface creation, rendering, frame-paced commits, hide, and
destroy. The remaining manual check from task 5.5 still needs the live game:

- a long streamed translation and rapid line changes;
- no stale panel after a newer one;
- pointer and keyboard passthrough while the overlay is visible;
- hide on pause and capture loss;
- render diagnostics visible during the session.

Run that check on the reference KDE machine and record the result before
archiving.
