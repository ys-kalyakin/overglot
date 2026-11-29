# Tasks

## 1. Scrollbar-free scrolling

- [x] 1.1 Add `theme::SCROLL_BAR_VISIBILITY` (`ScrollBarVisibility::AlwaysHidden`) and a `theme::handle_page_keys(ui)` helper that scrolls by 90% of the viewport on Page Up/Page Down and does nothing while `ctx.wants_keyboard_input()` is true. Verify with `cargo test -p overglot-app settings_ui::theme`.
- [x] 1.2 Use the hidden visibility and key handler in all three settings scroll sites: the page content in `settings_ui/mod.rs`, the wide Overlay inspector, and the narrow Overlay layout. Verify with `rg -n "ScrollArea::vertical" crates/overglot-app/src/settings_ui` showing each site applies `SCROLL_BAR_VISIBILITY` and calls `handle_page_keys`, then `cargo check -p overglot-app`.
- [x] 1.3 Update the existing theme test so it no longer requires a non-floating bar with reserved width, and instead asserts the shared hidden visibility constant; keep the typography and window-size assertions. Verify `cargo test -p overglot-app settings_ui::theme` passes.
- [x] 1.4 Update the **Window layout** section of `docs/settings.md`: remove the promise of a reserved scrollbar column and document wheel/trackpad and Page Up / Page Down scrolling. Verify the paragraph no longer mentions a reserved bar and names both key bindings.

## 2. Font-safe settings marks

- [x] 2.1 Add `theme::profile_marker(ui, active)` that paints a filled accent circle or a hollow muted circle, with an accessible hover label, and use it in the Profiles list instead of `●`/`○`. Verify `rg -n "●|○" crates/overglot-app/src/settings_ui` returns no matches and `cargo check -p overglot-app` succeeds.
- [x] 2.2 Replace the engine reorder `↑`/`↓` ghost buttons with compact **Выше**/**Ниже** labels. Verify `rg -n "↑|↓" crates/overglot-app/src/settings_ui` returns no matches and the engine chain still renders in `cargo check -p overglot-app`.
- [x] 2.3 Replace the remaining missing-shape arrows in the settings window: the language-pair `→` with `в` and the Bergamot `→` with `Цель:`. Verify the audit `rg -n "●|○|↑|↓|→" crates/overglot-app/src/settings_ui` returns no matches.

## 3. Labeled history controls

- [x] 3.1 In the Overlay **История** card, add **Предыдущих реплик** above the `0–4` group and **Строк в реплике** above the `1–4` group, with 10 px separation, and update the help text to explain how each value affects visible history and panel height. Verify both labels and both segmented groups are present in `settings_ui/overlay.rs` and `cargo test -p overglot-app settings_ui` passes.
- [x] 3.2 Update the Overlay/history wording in `docs/settings.md` so the two values are named the same way as the controls. Verify the documented names match the labels in `overlay.rs`.

## 4. Target language picker

- [x] 4.1 Add a `TARGET_LANGUAGES` table for `ru`, `en`, `ja`, `de`, `fr`, `es`, `zh`, `ko`, and `uk` with Russian labels, plus `target_language_label(code)`. Add unit tests for known and unknown codes and for unique non-empty labels; verify `cargo test -p overglot-app settings_ui::pages` passes.
- [x] 4.2 Add a transient `target_language_custom` flag to `SettingsApp`, initialize it to false, and reset it in `after_profile_change`, `reload_after_external_profile_change`, and the external-profile-change branch of `poll_profile_changes`. Verify `cargo check -p overglot-app` succeeds.
- [x] 4.3 Replace the target-language `TextEdit` with the labeled common-language `ComboBox` plus **Другой код…** custom mode. Show known labels as `Русский (ru)`, show an existing unknown code as its raw value, keep the inline `target_language` error, and save changes through `SettingsDraft::edit`. Verify with `cargo test -p overglot-app settings_ui` and a manual check that selecting a common language and entering a custom code both update the draft.
- [x] 4.4 Update the **Languages and context** section of `docs/settings.md`: replace "target language: free text" with the picker, list the common languages, and explain the custom-code entry. Verify the documented options match `TARGET_LANGUAGES`.

## 5. Integration verification

- [x] 5.1 Run `cargo fmt --check`, `cargo clippy -p overglot-app --all-targets`, and `cargo test -p overglot-app`; confirm all pass.
- [x] 5.2 At 1280x860 and at the 860x620 minimum, smoke-test the settings window: no scrollbar track, wheel and Page Up/Page Down scroll every page and the Overlay inspector, right-aligned values are fully visible, Profiles/Translation/Overview show no missing-glyph boxes, both history labels are readable, and the target picker shows both a common language and a custom code.
- [x] 5.3 Run `openspec validate "polish-settings-interface" --strict` and confirm the change has no validation errors or warnings.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived specs and docs contain the new scrollbar, marks, history, and target-language behavior.
