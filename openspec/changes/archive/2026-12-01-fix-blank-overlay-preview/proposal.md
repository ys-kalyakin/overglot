# Proposal

## Why

The Overlay page preview can render as an empty black panel when the active overlay has no history slots, the preview's Pending state is enabled, and the pending placeholder mode is `none`. The panel is technically correct, but users cannot distinguish it from a broken preview, and changes to text size, color, or font appear to have no effect because there is no visible text to update.

## What Changes

- The preview composes a visible current translation sample when the configured preview content would otherwise contain no visible text.
- The preview still shows the pending source text or dots when a placeholder mode makes them visible.
- The preview still honors the configured history slots and pending state whenever those entries have visible text.
- Add a regression test that pins the non-empty preview behavior for `history_slots = 0` with `placeholder = none`.
- Document the fallback in the English and Russian guides.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `app-settings`: new **Readable preview when pending content is hidden** requirement guarantees the preview is never rendered as a completely empty panel when a visible sample can be substituted.

## Impact

- `crates/overglot-app/src/settings_ui/preview.rs`
- Preview unit tests in the same module
- `docs/book/en/src/settings.md` and `docs/book/ru/src/settings.md`
- No configuration format, runtime overlay, or public API changes.
