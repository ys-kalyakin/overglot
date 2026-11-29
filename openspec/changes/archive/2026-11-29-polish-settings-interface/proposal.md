# Proposal

## Why

The settings window has several rough edges that make it feel broken: it permanently shows a thick scrollbar, profile and engine controls depend on symbol glyphs the bundled font does not render (so users see empty boxes), the two numeric history controls have no labels, and the target language is a bare text field while the source language is a picker. These are small defects individually, but together they make common setup tasks unclear and look like rendering bugs.

## What Changes

- Remove the persistent scrollbars from the settings pages and the Overlay inspector. Content keeps scrolling with the wheel/trackpad and with Page Up/Page Down, but no scrollbar track is drawn and no bar width is reserved.
- Stop using decorative text glyphs that the bundled UI font lacks. The active-profile mark becomes a painted dot, engine reorder actions use "Выше"/"Ниже", and arrows, multiplication signs, and ellipses use Cyrillic or ASCII wording instead of symbol characters.
- Give the two numeric controls in the **История** card explicit labels: **Предыдущих реплик** (`0–4`) and **Строк в реплике** (`1–4`). Keep the existing preview/help behavior and explain how the values affect panel height.
- Replace the free-text target language field with a proper labeled picker. It offers common target languages (Russian, English, Japanese, German, French, Spanish, Chinese, Korean, Ukrainian), shows the current value for any code already saved, and keeps custom codes reachable through an explicit **Другой код…** entry.
- Update `docs/settings.md` to match the new controls and scrolling behavior.

Out of scope:

- Changing the configuration schema, validation rules, defaults, or the translation prompt.
- Reworking the settings page structure, navigation, typography scale, or window sizes.
- The tray menu's checkmark; its labels are rendered by the desktop environment, not by the egui settings window.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `app-settings`: the scrollbar requirement becomes scrollbar-free content with keyboard scrolling; language settings gain a target-language picker that preserves custom codes; overlay history controls gain visible labels; a font-safe marks requirement covers profile/engine/value presentation.

## Impact

- Settings UI: `crates/overglot-app/src/settings_ui/theme.rs`, `mod.rs`, `pages.rs`, and `overlay.rs`.
- Tests: settings UI unit tests for theme/scroll configuration, language option mapping, and history labels.
- Documentation: `docs/settings.md`.
- No persisted setting, config key, API, or runtime pipeline behavior changes.
