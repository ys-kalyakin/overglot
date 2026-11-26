# Proposal

## Why

In automatic mode the overlay always reserves the full dialogue history, so a single
subtitle is shown inside a large empty panel. Short OCR fragments also reach
translation and the panel, and adjacent duplicate rows still appear when two
recognized variants produce the same translation. These make the overlay look
unstable and pollute the dialogue history.

## What Changes

- Make the dialogue panel grow with populated history slots instead of always
  using the maximum height. One line uses one slot, two lines use two slots, and
  so on up to `history_slots + 1`; width remains fixed by `max_width_px`.
- Resize and reposition the layer-shell surface when the number of populated
  slots changes. The panel keeps the same side of the OCR region and anchors to
  the region edge (top edge for `below`, bottom edge for `above`) so it does not
  jump while growing. The preferred side is still chosen from the maximum panel
  size so it cannot flip mid-history.
- Add a persisted `pipeline.min_text_chars` setting, default `15`, with `0`
  disabling the filter. Recognized source text shorter than the threshold is
  treated as noise: it is not translated, does not receive a history slot, and
  does not appear in the overlay.
- Suppress adjacent duplicate rows. Near-duplicate or truncated variants of the
  current source are treated as the same subtitle, and when two visible ready
  rows would render identical text, only the newest row is displayed.
- Expose the new threshold in the settings UI and extend diagnostics so ignored
  short lines and collapsed duplicate rows are observable.
- Update overlay, pipeline, and settings documentation and tests.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `subtitle-overlay`: the panel height follows the number of populated dialogue
  slots up to the configured maximum while keeping a stable anchor, and
  identical adjacent translated rows are collapsed.
- `auto-translation-pipeline`: add a minimum recognized-text length before a line
  enters translation or display, and strengthen adjacent duplicate suppression
  for OCR variants.
- `app-settings`: persist and expose the minimum recognized-text length with a
  default of 15 characters.

## Impact

- `overglot-overlay`: dynamic `PanelLayout` height, anchored placement, surface
  resize/commit handling, rendering and placement tests.
- `overglot-app`: pipeline config, minimum-length filtering, duplicate
  suppression, panel construction, diagnostics, settings UI.
- `overglot-settings`: configuration schema, defaults, parsing, validation, and
  config tests.
- `overglot-core`: no new public type is expected; overlay style fields stay
  unchanged.
- Docs: `docs/overlay.md`, `docs/pipeline.md`, `docs/settings.md`, `docs/usage.md`,
  README configuration example.
- Compatibility: existing configuration files keep working; the new field uses
  its default when absent. Privacy and network behavior are unchanged.
