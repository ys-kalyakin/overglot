# Tasks

## 1. Fill the preview panel

- [x] 1.1 In `crates/overglot-overlay/src/positioner.rs`, pad every `maximum_panel` entry to `style.slot_lines.max(1)` lines: preserve existing entry text as the first line, append sample continuation lines, and build missing history slots from that many sample lines. Verify `maximum_panel_fills_every_slot` asserts every entry's line count and that existing current text is preserved.
- [x] 1.2 Render the positioning preview with `TextRenderer::render_panel_bounded` using `maximum.height` as the bound. Add a test that renders the default-style maximum panel and asserts its height equals the `PanelLayout::new` footprint height.

## 2. Align the preview with the live anchor

- [x] 2.1 In `render_positioner_frame`, blit the panel so its bottom edge sits at the footprint bottom instead of the footprint top. Update `frame_places_the_panel_at_the_requested_position` to assert the panel pixels start at the bottom-aligned offset and the area above remains footprint fill.
- [x] 2.2 Update `docs/settings.md` and `docs/overlay.md` to state that the positioning panel fills the maximum footprint and is bottom-aligned with the live manual anchor. Verify the wording matches the new tests and behavior.

## 3. Verification

- [x] 3.1 Run `cargo fmt --check` and verify it reports no changes.
- [x] 3.2 Run `cargo test -p overglot-overlay` and verify all positioner and layout tests pass.
- [x] 3.3 Run `cargo check --workspace` and `cargo test --workspace` and verify both succeed.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived result.
