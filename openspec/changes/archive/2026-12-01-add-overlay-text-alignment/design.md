# Design

## Context

See `proposal.md` for motivation. The current overlay style is a single serializable `OverlayStyle` shared by panel and in-place rendering. Panel lines are shaped left-aligned through a cached path; in-place cards hard-code `Align::Center`. The settings draft writes directly into `OverlayConfig`, and presets deliberately exclude the font family so a preset does not overwrite a user preference.

## Goals / Non-Goals

**Goals:**

- One persisted alignment value drives both panel and in-place rendering.
- Existing configurations without the key load as `left` without a warning.
- The settings control, preview, presets, and resets reflect the same value.
- Keep the existing wrapping, truncation, and card-fitting behavior unchanged.

**Non-Goals:**

- Per-mode or per-slot alignment.
- Vertical alignment or text direction changes.
- New presets or a migration of saved configurations.
- Changes to the shape cache architecture beyond what alignment requires.

## Decisions

### Add `TextAlign` to the core overlay style

Add a `TextAlign` enum next to the existing overlay enums, with `Left`, `Center`, and `Right`, `serde(rename_all = "lowercase")`, `Default = Left`, and `as_str()`. Add `text_align: TextAlign` to `OverlayStyle`, marked `#[serde(default)]` so direct style deserialization also accepts documents without the field. This matches how `PlaceholderMode` and `OverlayMode` already work and keeps the value available to every renderer and the settings UI.

Alternative: a string field with validation in `OverlayStyle::validate`. Rejected because an enum makes invalid states unrepresentable after parsing and matches the surrounding code.

### Parse `overlay.text_align` through the existing raw configuration path

Add `text_align: String` to `RawOverlay`, defaulting to `OverlayStyle::default().text_align.as_str()`. In `from_raw`, match `left`, `center`, and `right`; on an unknown value call the existing `warn` helper with `overlay.text_align` and keep the style default. Saving needs no extra code: `OverlayConfig` serializes the flattened style, so `text_align` is written automatically.

This preserves the current behavior for absent keys and reports typos rather than silently accepting them. It also keeps configuration parsing independent of the UI.

### Map alignment in the renderer; keep the left cache

In `layout.rs`, add a small helper from `TextAlign` to `Option<Align>`: `Left -> None`, `Center -> Some(Align::Center)`, `Right -> Some(Align::Right)`. `None` is cosmic-text's left default and is the only path that uses the existing shape cache. Change panel shaping (`shape_fitted`) and in-place shaping (`fit_card_text`, including its fallback) to derive the alignment from the style.

Alternative: pass `Some(Align::Left)` for left and cache all alignments. Rejected for this change because `ShapeSignature` does not include alignment, so caching centered buffers would require widening the cache key. Center and right text is re-shaped when the style or content changes, which is the existing cost profile for in-place cards.

The in-place draw origin stays `left + padding`; cosmic-text aligns each line inside the buffer width, so no separate x-offset math is needed. Previous cards inherit the same alignment because they are drawn with the same style.

### Put the control in the shared text card

`overlay_text_card` already serves both panel and in-place branches. Add a labeled `theme::segmented` control there with `Left`, `Center`, and `Right`, reading and writing `config.overlay.style.text_align` inside the existing `edit_if_changed` draft flow. Add catalog keys for the label and options, with Russian labels matching the catalog.

This makes the control visible in both modes with no new layout branch. Auto-save and live application come from the existing draft and control-channel flow.

### Treat alignment like the font family for presets and resets

`OverlayPreset::apply` must not copy `text_align`, and `matches` must ignore it, so a preset remains selected when the user changes only alignment and applying a preset keeps the user's alignment. `reset_group(Text)` sets it to `Left`; the full section reset already replaces the whole style with defaults.

Alternative: make alignment part of preset definitions. Rejected: presets already treat a personal text preference (font family) as orthogonal, and adding alignment to every preset would surprise users who only wanted a size/color change.

### Reflect alignment in the in-place preview

The panel preview already renders through `TextRenderer`, so it picks up the new style automatically. The in-place canvas draws text manually; map the alignment to an anchor:

- `Left`: `Align2::LEFT_TOP` at the left padding.
- `Center`: `Align2::CENTER_TOP` at the horizontal center of the card.
- `Right`: `Align2::RIGHT_TOP` at the right edge minus padding.

Keep the existing vertical offset and font scaling so only horizontal placement changes.

## Risks / Trade-offs

- **Old in-place configurations appear left-aligned after upgrade** → This is the chosen default; document it in the English and Russian guides and let users restore the old look with `center`.
- **Panel center/right alignment shifts short lines to the panel edge** → Expected behavior: the panel width is the styling width. Document that alignment is relative to the overlay panel/card.
- **Center/right panel text bypasses the shape cache** → Shaping happens on content or style changes, not continuously; in-place already works this way. If profiling shows a problem, widen the cache signature in a separate change.
- **Single-line in-place cards may look unchanged** → OCR cards are usually as wide as their text, so alignment is most visible on wrapped or multi-line cards. No rendering change is needed.
- **New key appears in every saved configuration** → Harmless; the default is stable and older versions ignore the unknown key.

## Migration Plan

No data migration. Existing configurations omit the key and load as `left`; saving adds `text_align = "left"`. Rolling back leaves the extra key in the file, which older versions ignore. Users who want the previous in-place appearance select `center` in the Text card.

## Open Questions

None.
