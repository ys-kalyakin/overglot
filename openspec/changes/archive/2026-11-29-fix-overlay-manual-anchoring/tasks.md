# Tasks

## 1. Manual placement math

- [x] 1.1 Update `PanelAnchor` documentation and the `manual` branch of `placement::anchor` so the anchor stores the bottom edge of the maximum footprint (`clamped_y + max_height`). Verify with `cargo test -p overglot-overlay placement`.
- [x] 1.2 Update `placement::anchored_rect` so `manual` places the actual height at `edge - actual_height`, matching `above`, while keeping the output clamp. Verify with `cargo test -p overglot-overlay placement`.
- [x] 1.3 Replace the manual placement tests with cases for: saved top-left still used for the maximum footprint, a compact panel bottom pinned to the footprint bottom, upward growth with a fixed bottom edge, growth capped at the footprint top, and maximum-rectangle overlap unchanged. Verify with `cargo test -p overglot-overlay --test placement` and the unit tests in `placement.rs`.

## 2. Backend and positioning session

- [x] 2.1 Update `PanelGeometry` manual tests so the compact panel's bottom edge equals the maximum footprint's bottom, and add a one-slot-after-confirmation case. Verify with `cargo test -p overglot-overlay backend`.
- [x] 2.2 Add a positioner test that compares the confirmed maximum-footprint bottom with the live `placement::anchored_rect` bottom for `manual` and `above`. Verify with `cargo test -p overglot-overlay positioner`.
- [x] 2.3 Add an integration test that starts from a saved maximum-footprint top-left, places a one-slot panel, and asserts the line sits at the footprint bottom. Verify with `cargo test -p overglot-overlay`.

## 3. Profile override reset

- [x] 3.1 Add read-only accessors for the active profile's overlay position and the global position to `SettingsController`. Verify with `cargo test -p overglot-settings controller`.
- [x] 3.2 Add `SettingsController::clear_overlay_position_override()` that removes the profile's stored position, saves the profile, and recomputes the merged config. Verify a controller test that the merged position falls back to global, other profile fields survive, manual coordinates are gone, and a reload keeps the inherited position.
- [x] 3.3 Add a controller test that a later global placement change applies after the override is cleared. Verify with `cargo test -p overglot-settings controller`.
- [x] 3.4 Add a runtime regression test that switching from a profile with `manual` to one with `above` recreates the overlay with the new profile's placement, proving the active profile stays authoritative. Verify with `cargo test -p overglot-app switching_profiles`.

## 4. Settings UI

- [x] 4.1 Show the effective position source in the Position card: profile override with mode/gap/manual coordinates, or global defaults. Add the explicit clear-override action and update the draft position from the merged config after it succeeds. Verify the source-label helper with a unit test and the action by manual inspection of the page.
- [x] 4.2 Verify that switching from a stored `manual` override to `above` in the draft saves to the active profile and survives a reload; add the regression test under `crates/overglot-settings/src/controller.rs` or the settings UI tests. Run `cargo test -p overglot-settings` and `cargo test -p overglot-app settings_ui`.
- [x] 4.3 Ensure the existing position reset and the new clear action do not leave stale manual coordinates or a re-created override; verify with the reset tests and the new clear test.

## 5. Runtime diagnostics

- [x] 5.1 Extend the overlay placement debug log with whether the effective position came from the profile or global defaults. Verify with `cargo check -p overglot-app` and `cargo test -p overglot-app`.

## 6. Documentation

- [x] 6.1 Update `docs/overlay.md` and `README.md` to describe the manual maximum-footprint top-left, the fixed bottom edge, upward growth, and the unchanged maximum-rectangle overlap rule. Verify the documented terms match the code and tests.
- [x] 6.2 Update `docs/settings.md` and `docs/usage.md` to describe the position source label, the clear-override action and its loss of manual coordinates, and the newest-line-at-the-bottom behavior. Verify the UI strings match the docs.

## 7. Final verification

- [x] 7.1 Run `cargo fmt --all -- --check`, `cargo check --workspace`, and `cargo test --workspace`; confirm all pass.
- [x] 7.2 Run `openspec validate fix-overlay-manual-anchoring --strict` and confirm the change is valid.

## Workflow follow-up

- Archive the change after review and verification.
- Verify the archived specs contain the manual bottom anchor, position source, and reset behavior.
