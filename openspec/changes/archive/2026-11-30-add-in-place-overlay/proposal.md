# Proposal

## Why

The current overlay is one panel placed below, above, or over the OCR region. That
works for dialogue, but menus, HUD labels, and short interface text are disconnected
from their source: the player has to look away from the label to read the translation.
In-place rendering puts an opaque translated block exactly over each recognized text
block, so the translation reads as part of the game UI.

The OCR engine already detects individual text boxes, and the panel overlay is stable.
The missing piece is preserving those boxes through the pipeline and rendering them.

## What Changes

- Add a per-profile overlay display mode: `panel` (current behavior, default) or
  `in_place`.
- Preserve recognized physical-line blocks and their geometry through the OCR result.
  The existing assembled text remains available for the panel mode.
- In in-place mode, translate each block independently, keep unchanged blocks across
  frames, cancel translations for blocks that disappeared, bound concurrent requests,
  and reuse the existing translation cache.
- Render a transparent layer-shell surface exactly over the OCR region, with an opaque
  background block and translated text at each OCR block position. Use the existing
  overlay font and colors; wrap or shrink text to fit. The surface stays click-through
  and above fullscreen windows.
- In-place mode has no panel history, previous slots, pending placeholders, or minimum
  visible time. It shows only the current frame's blocks.
- Require capture exclusion while the in-place surface covers the OCR region. If
  exclusion is unavailable, report an actionable error and do not render overlapping
  blocks; do not silently feed the overlay back into OCR.
- Add the per-profile mode control and preview to settings, with panel-only controls
  disabled in in-place mode, and RU/EN labels.
- Document the mode and add unit, pipeline, overlay, settings, and migration tests.

No breaking changes: profiles without a mode continue to use the panel overlay.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `subtitle-ocr`: expose recognized physical-line blocks and their frame-local geometry.
- `subtitle-overlay`: add the in-place rendering mode and extend capture-safe overlapping
  behavior to it.
- `auto-translation-pipeline`: add per-block in-place translation, reconciliation, and
  the no-history lifecycle.
- `game-profiles`: add the per-profile overlay display mode and its migration, switch,
  duplicate, and clear behavior.
- `app-settings`: add the mode control, preview behavior, and disabled panel-only
  controls.

## Impact

- `overglot-core`: OCR outcome geometry types, overlay mode/content types, profile
  overlay mode.
- `overglot-ocr`: preserve block geometry from detector boxes through assembly.
- `overglot-app`: pipeline block reconciliation and translation scheduling, runtime
  overlay requests and capture exclusion, settings wiring.
- `overglot-overlay`: region-sized transparent surface with per-block opaque rendering.
- `overglot-settings`: profile TOML parsing/serialization, migration, settings UI, and
  localization catalogs.
- Tests and docs across those crates. No new dependencies and no translation-provider
  changes.
