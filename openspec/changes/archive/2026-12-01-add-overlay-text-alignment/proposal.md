# Proposal

## Why

Overlay text alignment is fixed in code: the panel renders every line left-aligned while in-place cards always center their text. Users cannot match the translation to the game's subtitle style, so centered dialogue boxes look misaligned in the panel and left-aligned game text looks wrong under an in-place card.

## What Changes

- Add a persisted `overlay.text_align` appearance setting with the values `left`, `center`, and `right`; the default is `left`.
- Apply the setting to every rendered line in panel mode and to every in-place card, including the previous-phrase card.
- Expose a **Text alignment** segmented control in the Overlay page's existing **Text** card, visible in both panel and in-place modes, with an immediate live preview.
- Presets keep the selected alignment, like the font family. The Text group reset and the full Overlay reset restore `left`.
- Parse and save the key through the existing configuration flow; an unknown stored value warns and falls back to `left`.
- Document the setting in the English and Russian guide and the `[overlay]` configuration table.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `subtitle-overlay`: new **Configurable overlay text alignment** requirement covers persistence, panel and in-place rendering, live updates, and invalid-value fallback.
- `app-settings`: new **Overlay text alignment control** requirement covers the control, live preview, preset preservation, and reset behavior.

## Impact

- `crates/overglot-core/src/overlay.rs` — `TextAlign` type and `OverlayStyle::text_align`.
- `crates/overglot-overlay/src/layout.rs` — panel shaping and in-place card shaping.
- `crates/overglot-settings/src/config.rs` — raw key parsing, validation, default, and persistence.
- `crates/overglot-app/src/settings_ui/overlay.rs`, `preview.rs`, `presets.rs` — control, preview, preset, and reset behavior.
- `crates/overglot-i18n/src/catalog.rs` — Russian and English labels.
- `docs/book/en/src/overlay.md`, `docs/book/ru/src/overlay.md`, `docs/book/en/src/configuration.md`, `docs/book/ru/src/configuration.md`.
- No breaking API or file-format changes; existing configs without the key keep working and default to `left`.
