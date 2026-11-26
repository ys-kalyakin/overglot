# Proposal

## Why

The overlay is the product's visible surface, but its settings are buried in a collapsed
"Capture, overlay, and pipeline" section inside a single scrolling form. The controls use
internal names (`history_slots`, `slot_lines`, `previous_alpha`), give no explanation, and
offer no preview, so a user must switch to the game to judge every font, color, or padding
change. The same window mixes first-run setup, credentials, model management, and pipeline
tuning, and keeps a redundant `Apply now`/`Revert` footer next to an existing debounced
auto-save.

This is the remaining usability gap now that the dynamic overlay layout and duplicate
suppression work is nearly complete: the overlay can be tuned live, but the tuning surface
does not show the result.

## What Changes

- Replace the single scrolling settings form with a navigation shell: Overview, Overlay,
  Translation, Capture, Advanced, and a Setup entry while onboarding is incomplete.
- Make Overlay a first-class page with a live WYSIWYG preview rendered from the same layout
  and painter as the real overlay, using a stylized mock game scene instead of a captured
  frame.
- Group overlay controls by intent with human labels and short help text: position, text,
  panel, history, pending placeholder, and dialogue behavior.
- Add overlay presets (`Default`, `Cinema`, `Compact`, `High contrast`) and a per-section
  reset; any manual edit switches the preset indicator to `Custom`.
- Let the preview show history and pending-translation states so placeholders and
  previous-line dimming can be inspected without waiting for a live subtitle.
- Replace the footer `Apply now`/`Revert` pair with the existing auto-save plus a clear
  `Saved`/`Saving`/error status and inline validation at the affected field.
- Move technical controls (pipeline timing, concurrency, backend selection, diagnostics)
  into Advanced, and move the first-run checklist into a dedicated Setup page.
- Keep every existing setting, range, default, and persistence behavior; no configuration
  schema change is required.
- Out of scope for this change: a compact tray HUD, a temporary test panel on the real game
  screen, and automatic system light/dark theming.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `app-settings`: the settings UI gains navigable sections, a live overlay preview,
  presets, per-section reset, inline validation, and an explicit save state while
  continuing to expose and persist all existing overlay, dialogue, capture, and
  translation settings.

## Impact

- `crates/overglot-app/src/settings_ui/`: new window shell, navigation, Overlay page,
  preview texture, presets, validation and save-state presentation.
- `crates/overglot-overlay`: reuse the existing public panel layout, text shaping, and
  placement logic for the preview; no runtime overlay behavior changes and no new overlay
  API is expected.
- `crates/overglot-settings`: no schema, default, or validation changes; reuse
  `SettingsController` and `SettingsDraft`.
- Docs: `docs/settings.md` and `docs/usage.md` describe the new navigation and the Overlay
  page; the README configuration example is unchanged.
- No changes to capture, OCR, translation, or the persisted TOML format.
- Verification: UI-state tests for presets, reset, preview content, and save/error states,
  plus the existing workspace test suite and a manual KDE visual check.
