# Design

## Context

See `proposal.md` for the motivation. The preview content is composed in `crates/overglot-app/src/settings_ui/preview.rs` by `build_preview_content`, which special-cases a panel with one slot to return only a pending placeholder when the preview Pending control is enabled. The overlay renderer hides placeholder entries when `PlaceholderMode::None`, so that content produces a valid texture containing only the panel background. The texture upload and painter are working; the preview simply has no glyphs to show.

The live overlay behavior is correct: a pending entry with `placeholder = none` reserves a blank slot. The preview must stay useful without changing that runtime behavior.

## Goals / Non-Goals

**Goals:**

- Keep the Overlay page preview readable when the configured content contains no visible text.
- Preserve the existing preview behavior for visible pending placeholders (`source`, `dots`).
- Keep the fallback local to preview composition; no runtime overlay or configuration changes.
- Pin the behavior with a unit test that fails on an empty panel.

**Non-Goals:**

- Changing live overlay slot allocation or placeholder semantics.
- Changing how history slots are counted in the live overlay.
- Adding new preview controls or a redesign of the preview card.
- Changing panel height, placement, or text rendering.

## Decisions

### Detect invisible content after composing and trimming

`build_preview_content` will build the entries as it does today, trim them to the available slots, and then check whether any entry will render visible text. A placeholder entry is visible when `style.placeholder` is `source` or `dots`; a non-placeholder entry is visible when its text is non-empty. If no entry is visible, the function returns a single current sample instead.

This keeps the existing priority order for content that has visible text and fixes the blank case at the point where the content is chosen.

Alternatives considered:

- **Remove the single-slot pending special case.** It makes the current sample win, but it also removes the pending-only preview when the placeholder is `source` or `dots`.
- **Show only an explanatory message.** It leaves the user unable to inspect font, color, and size changes, which is the reported symptom.
- **Change the live overlay to draw the current entry instead of a blank pending slot.** That changes runtime behavior and is outside this bug.

### Use the existing sample entries

The fallback uses `SAMPLE_CURRENT` as a normal current entry. The renderer already treats the current entry as growable, so the preview shows a full sample and responds to text settings. No new sample text or i18n key is needed.

### Keep the fallback silent in the UI

The preview shows a representative sample instead of an empty panel. A separate hint would require new localized strings and documentation, and the user's goal is to inspect appearance. The limitation is documented in the guide: when the pending placeholder is hidden and the panel has no other visible entry, the preview shows a sample translation while the live panel stays blank until the translation arrives.

## Risks / Trade-offs

- **The preview no longer matches a genuinely blank live panel in this edge case.** → The runtime overlay is unchanged; the guide explains that the preview substitutes a sample so appearance controls remain inspectable.
- **The visibility check can drift from the renderer's placeholder logic.** → Keep the check next to `build_preview_content`, cover `placeholder = none` with a content test, and assert rendered pixels are non-empty for the same configuration.
- **Changing the fallback condition could hide the pending sample.** → Add a test that `placeholder = source` still returns the pending sample with zero history slots.

## Migration Plan

No migration. The change is a preview-only behavior fix with no persisted data or configuration changes.

## Open Questions

None.
