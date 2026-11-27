# Tasks

## 1. Theme typography and density

- [x] 1.1 Complete the shared theme metrics in `crates/overglot-app/src/settings_ui/theme.rs`: `Heading` 26, `Body` 15.5, `Button` 15, `Small` 13, `Monospace` 14; `item_spacing` 10×10, `button_padding` 14×9, `interact_size` 36×32, `slider_width` 220, `combo_width`/`text_edit_width` 160/280, card inner margin 18, `SIDEBAR_WIDTH`/`PAGE_PADDING` 188/28. Verify with the `theme_keeps_text_legible_and_scrollbars_out_of_the_content` test extended to assert every minimum size, and run `cargo test -p overglot-app settings_ui::theme`.
- [x] 1.2 Replace the remaining hard-coded small sizes in `settings_ui/mod.rs` and `settings_ui/pages.rs`: page title/subtitle 26/14, navigation row height 38, app mark 30, setup status mark 22. Verify no stale values remain with `rg -n "22\\.0|12\\.0|34\\.0|26\\.0|20\\.0" crates/overglot-app/src/settings_ui` and confirm only intentional preview/overlay sizes remain.
- [x] 1.3 Enlarge the preview annotations in `settings_ui/preview.rs`: the “Регион субтитров” label from 9 to 11 and the preview error text from 11 to 13. Verify the preview test still renders non-empty pixels with `cargo test -p overglot-app settings_ui::preview`.

## 2. Non-overlapping scrollbar

- [x] 2.1 Keep the vertical scrollbar non-floating with a 12 px bar, 6 px inner margin, and 4 px outer margin. Verify `ScrollStyle::allocated_width()` reserves at least 20 px and the inner margin is at least 4 px by extending the theme test with those assertions; run `cargo test -p overglot-app settings_ui::theme`.
- [x] 2.2 Fix the wide Overlay inspector in `settings_ui/overlay.rs`: remove `ui.set_width(inspector_width)` inside the inspector `ScrollArea` and let the content use the scroll area's available width, so the reserved bar cannot clip right-aligned values. Verify with `cargo test -p overglot-app settings_ui::overlay` and a visual check at a wide window size.
- [x] 2.3 Verify the numeric rows keep their 4 px trailing inset in `theme::slider_row` and `theme::value_row`, and that no readout is painted under the bar. Verify by opening every page with enough content to scroll and confirming each right-aligned value stays fully visible with a visible gap to the scrollbar.

## 3. Window sizing

- [x] 3.1 Extract the default and minimum settings window sizes into constants in `theme.rs` (`1280 × 860` and `860 × 620`) and use them in `run_settings` in `settings_ui/mod.rs`. Verify the theme test asserts the default is at least 1200 × 840 and larger than the minimum, then run `cargo test -p overglot-app settings_ui::theme`.
- [x] 3.2 Verify the minimum window size keeps navigation usable, content reachable with vertical scrolling only, and the Overlay page in its narrow single-column layout with no horizontal scrollbar. Verify by resizing a running settings window to the minimum and checking every page.

## 4. Documentation and integration

- [x] 4.1 Update `docs/settings.md` “Window layout” with the default/minimum window sizes and the reserved non-floating scrollbar, and add the theme sizing/scrollbar test to the “Verification” list. Verify the statements match the constants and run `cargo test -p overglot-app settings_ui::theme`.
- [x] 4.2 Run `cargo fmt --check`, `cargo check --workspace`, and `cargo test --workspace`; then open `cargo run -p overglot-app -- settings` and confirm at default size that body/help/numeric text is legible, no label is clipped, and every right-aligned value is clear of the scrollbar.

## Workflow follow-up

- Archive the change after the review requirements are satisfied and verify the archived delta.
