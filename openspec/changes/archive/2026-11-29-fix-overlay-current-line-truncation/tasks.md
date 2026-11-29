# Tasks

## 1. Layout and shape cache

- [x] 1.1 Relax `PanelLayout::with_slot_lines` so only the last slot may exceed `slot_lines`; keep rejecting a non-last slot over the cap and update the doc comment. Verify in `crates/overglot-overlay/tests/layout.rs` that `[3]` is accepted, `[3, 1]` is rejected, and the resulting height follows the actual line counts; run `cargo test -p overglot-overlay --test layout`.
- [x] 1.2 Key `ShapedCache` by `(text, max_lines)` and remove `max_lines` from `ShapeSignature` so shapes at different caps coexist and changing the current cap no longer clears the cache. Verify a unit test in `crates/overglot-overlay/src/layout.rs` shapes the same text at one and three lines, gets the correct line count for each, and does not clear the cache when the cap alternates; run `cargo test -p overglot-overlay --lib layout`.

## 2. Renderer

- [x] 2.1 Add bounded `render_panel_into`/`render_panel` variants, make the existing methods delegate with the maximum footprint plus the 64-line safety allowance, and make `TextRenderer::render` use the one-entry maximum-footprint budget. Verify `cargo test -p overglot-overlay --lib`.
- [x] 2.2 Shape previous entries at `slot_lines`, compute the newest entry's cap from the remaining height budget, enforce at least one line, and build the panel layout from the actual line counts. Verify tests: a long newest entry wraps beyond `slot_lines` and grows the panel; a long previous entry stays capped and ellipsized; a pending newest entry grows like a ready one; a budget that cannot fit the full text produces an ellipsis while the panel stays within the budget; run `cargo test -p overglot-overlay --lib`.
- [x] 2.3 Add an incremental-render test where the current entry grows and then shrinks, comparing the damaged render with a full render across the height changes. Verify `cargo test -p overglot-overlay --lib`.
- [x] 2.4 Update the rendering and shape-cache sections of `docs/overlay.md` and the `slot_lines` description in `docs/pipeline.md` to distinguish the newest entry from previous entries. Verify the edited sections describe current growth and previous-entry truncation consistently.

## 3. Backend and placement

- [x] 3.1 Add `PanelGeometry::render_height_budget` for `below`, `above`, `overlay`, and `manual`, pass it to the bounded renderer in `show`, and keep the anchor and maximum-footprint preparation unchanged. Verify unit tests in `crates/overglot-overlay/src/backend.rs` assert the budget and placement for all four modes, and that a long current grows the surface beyond the initial maximum footprint while staying inside the output; run `cargo test -p overglot-overlay --lib backend`.
- [x] 3.2 Cap manual growth at `avoid.bottom()` when the panel x-range intersects the OCR region and the panel bottom is below it; leave other manual placements and adjacent modes unrestricted. Verify tests cover growth stopping exactly at the region edge, no intersection with the region, non-overlapping x-ranges, and a manual footprint that already overlaps the region (growth unchanged); run `cargo test -p overglot-overlay --lib backend`.
- [x] 3.3 Verify capture-overlap decisions still use the maximum footprint and existing app tests still pass, including the `overlay` placement case. Run `cargo test -p overglot-app runtime::capture`.
- [x] 3.4 Update the placement and manual-growth sections of `docs/overlay.md` and the corresponding capture-safety wording so the region boundary and maximum-footprint anchor are documented. Verify the section names the manual region limit and keeps the capture-exclusion rule accurate.

## 4. App integration, settings, and docs

- [x] 4.1 Lengthen the preview's current sample so it exceeds `slot_lines` at the preview width, and add a preview test that the current entry grows the panel while previous samples remain capped and ellipsized. Run `cargo test -p overglot-app settings_ui::preview`.
- [x] 4.2 Update the `Строк в реплике` help text and any related localization strings to say it caps previous entries and that the current entry wraps fully within output space. Verify the Overlay page help text and `cargo test -p overglot-app`.
- [x] 4.3 Update pipeline and translation e2e expectations that assume every slot is limited to `slot_lines`, and add a case where a long current translation grows the rendered panel. Verify `cargo test -p overglot-app --test pipeline --test translation_e2e`.
- [x] 4.4 Update `docs/settings.md`, `docs/usage.md`, and the `slot_lines` example in `README.md` so `slot_lines` is described as the previous-entry cap and the newest entry is documented as growing within output space. Verify with `rg` that no stale claim says truncation never changes the panel size for the current entry, and review each edited section (the overlay and pipeline docs were updated in tasks 2.4 and 3.4).

## 5. Integration verification

- [x] 5.1 Run `cargo fmt --check`, `cargo check --workspace`, and `cargo test --workspace`; all must pass.
- [x] 5.2 Run `openspec validate fix-overlay-current-line-truncation --strict`; it must pass.
- [x] 5.3 Run the app with a deliberately long current translation in `below`, `overlay`, and `manual` placements; confirm the full text appears until the output or region boundary, and older entries still truncate. Record the observed result.

## Workflow follow-up

- Archive the change after review and after the implementation is merged.
- Verify the archived specs and the final change status.
