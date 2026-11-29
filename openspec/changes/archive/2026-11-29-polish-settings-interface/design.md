# Design

## Context

The settings window is a standalone `eframe`/`egui` application. All pages share `theme::configure`, which currently configures a non-floating, 12 px scrollbar with reserved layout width. Three `ScrollArea` sites exist: the page content in `settings_ui/mod.rs`, the Overlay inspector in `settings_ui/overlay.rs`, and the narrow Overlay layout. There is no keyboard page-scrolling handler.

Profile rows use `●`/`○` text markers, engine ordering uses `↑`/`↓`, and several labels use `→`, `×`, `−`, and `…`. The bundled UI font renders Cyrillic, but the geometric-shape and arrow glyphs fall back to missing-glyph boxes.

The target language is persisted as a free-form `String` and validated only as non-empty. The translation prompt maps nine common codes (`ru`, `en`, `ja`, `de`, `fr`, `es`, `zh`, `ko`, `uk`) to English language names and passes other codes through. The source language is already a segmented picker.

The Overlay History card exposes `history_slots` (`0..=4`) and `slot_lines` (`1..=4`) as two unlabeled numeric segmented controls.

See proposal.md - Why for the user-facing motivation and the `app-settings` delta for required behavior.

## Goals / Non-Goals

**Goals:**

- Remove persistent scrollbar chrome while preserving wheel, trackpad, drag, and keyboard scrolling.
- Eliminate missing-glyph boxes in the settings window without adding a bundled symbol font.
- Make both history values self-explanatory and keep their persistence and preview behavior unchanged.
- Give the target language a labeled picker without breaking stored custom codes or the config schema.

**Non-Goals:**

- Changing the settings page structure, navigation, typography scale, window size, or auto-save flow.
- Changing translation behavior, language-code validation, prompt construction, or cache identity.
- Changing the tray menu, whose labels are drawn by the desktop environment.
- Adding a user-configurable UI scale or font family for settings.

## Decisions

### Hide scrollbars per scroll area, not globally by zeroing the bar width

Use `ScrollBarVisibility::AlwaysHidden` on the three settings `ScrollArea` sites through a shared `theme::SCROLL_BAR_VISIBILITY` constant. With `AlwaysHidden`, egui still processes wheel, trackpad, and drag scrolling but reports no shown bars, so it does not reserve the old 22 px column. Page content therefore uses the full width and right-aligned values stay inside the content edge.

Add `theme::handle_page_keys(ui)`, called at the top of each scroll viewport closure. When no text field or other widget wants keyboard input, Page Down and Page Up call `ui.scroll_with_delta` by 90% of `ui.clip_rect().height()`. This keeps scrolling available for keyboard users without a visible track.

Alternatives considered:
- **`VisibleWhenNeeded` or auto-hide on hover**: keeps a track and contradicts the requested removal; rejected.
- **Set `Spacing::scroll.bar_width = 0` globally**: hides the bar but also breaks any future scrollable popup or debug window, and still does not provide keyboard page scrolling; rejected.
- **Custom pagination or page tabs**: a larger structural change than the reported defect; rejected.

### Use painted marks and plain words instead of symbol glyphs

Add `theme::profile_marker(ui, active)` that allocates a small square and paints a filled accent circle for the active profile or a hollow muted circle for others, with a hover label for accessibility. Replace the engine order glyph buttons with compact ghost buttons labeled **Выше** and **Ниже**. Replace remaining decorative symbols with font-safe text:

| Current | Replacement |
| --- | --- |
| `●` / `○` | painted profile marker |
| `↑` / `↓` | **Выше** / **Ниже** |
| language pair `→` | `в` (for example, `ja в ru`) |
| Bergamot pair `→` | `Цель: ru` |

Punctuation the bundled font already covers (`×`, `−`, `…`, `·`) may remain; the audit targets the missing-shape and arrow classes rather than all non-ASCII text.

Alternatives considered:
- **Bundle a symbol font**: adds distribution size and still leaves ambiguity about coverage; rejected.
- **Use egui's emoji font**: the current missing-glyph boxes show that the required symbols are not reliably covered; rejected.
- **Keep glyphs and add tooltips**: does not fix the visual defect; rejected.

### Label the history controls above their segmented groups

Render **Предыдущих реплик** above the `0..=4` group and **Строк в реплике** above the `1..=4` group, separated by 10 px. Keep the segmented controls and the existing fields; update the help text to explain that the first value controls how many past lines stay visible and the second controls how many wrapped lines each line can occupy, and that both affect panel height.

Alternatives considered:
- **Sliders with numeric readouts**: consistent with other pages, but loses the fast one-click selection for a five-value range; rejected.
- **One combined "history size" control**: the two values are independent and affect layout differently; rejected.

### Target language: common-language picker plus an explicit custom mode

Keep `general.target_language` as a string. Define a UI-local `TARGET_LANGUAGES` table of nine common codes and Russian labels, plus `target_language_label(code)`. Render a labeled `ComboBox`:

- The selected text is `Русский (ru)` for a known code and the raw code for an unknown one.
- The menu lists every common language with its label and code, then **Другой код…**.
- Choosing **Другой код…** sets `SettingsApp::target_language_custom` and shows a single-line text field with the current code and the hint `код языка, например pt`.
- Choosing a common language clears the custom flag and saves the selected code.
- If the active profile already stores an unknown code, the control starts in custom mode and shows that code instead of silently falling back to Russian.

`target_language_custom` is transient UI state and is reset when the active profile changes or the draft is reloaded. An empty custom value keeps the existing `target_language` validation error and leaves the saved value untouched.

Alternatives considered:
- **Fixed enum in `overglot-core`**: breaks existing custom codes and changes validation/config behavior; rejected.
- **Editable free-text field with a suggestion menu**: not available as a native egui widget and requires more custom state than the explicit custom mode; rejected.
- **Only the nine common languages**: a regression for users with provider-supported codes outside the list; rejected.

### Keep saving, preview, and profile behavior untouched

All edits continue through `SettingsDraft::edit`/`edit_if_changed`, the 500 ms debounce, and the existing profile-switch save guard. History and target-language changes do not clear the cache or require a restart, matching the current behavior.

## Risks / Trade-offs

- **Hidden scrollbars reduce scroll affordance** → wheel/trackpad/drag still work, Page Up/Page Down are documented and implemented, and page content keeps clear card boundaries; no reserved bar column is reintroduced.
- **Page keys may conflict with text entry** → `handle_page_keys` does nothing while `ctx.wants_keyboard_input()` is true.
- **Painted profile markers carry no text state for screen readers** → add a hover label ("Активный профиль"/"Неактивный профиль") and keep the existing **Выбрать** action on inactive rows.
- **"Выше"/"Ниже" buttons are wider than arrows** → the engine chain already uses `horizontal_wrapped`, so compact ghost buttons wrap instead of clipping.
- **Custom target codes are still only checked for non-emptiness** → unchanged behavior; providers remain responsible for accepting the code, and the prompt passes unknown codes through as before.
- **A future non-settings scroll area could accidentally show bars** → the shared `theme::SCROLL_BAR_VISIBILITY` constant and the scroll helper keep the intent discoverable; the theme test asserts the constant.

## Migration Plan

No migration is required. Existing target-language strings, including codes outside the common list, remain valid and load unchanged. No config key, file format, or runtime API changes. Rollback is a revert of the settings UI and docs edits.

## Verification

- `cargo test -p overglot-app settings_ui` for theme constants, target-language mapping, and existing settings tests.
- `cargo fmt --check` and `cargo clippy -p overglot-app --all-targets`.
- Manual check at 1280x860 and 860x620: no scrollbar track, wheel and Page Up/Page Down scroll, right-aligned values fully visible, no missing-glyph boxes on Profiles, Translation, Overview, or the Overlay page, both history labels visible, target picker works for known and custom codes.
- `rg` audit of `crates/overglot-app/src/settings_ui` for `●|○|↑|↓|→` after the edits.
