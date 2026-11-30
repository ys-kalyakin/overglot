# Proposal

## Why

A subtitle region often includes fixed HUD elements, logos, or watermarks at its
edges. The picker only supports one plain rectangle, so the user must shrink the
region to avoid that noise and loses subtitle coverage. Edge-attached cutouts let
the user keep the full subtitle strip while excluding known fixed content from
OCR.

## What Changes

- Extend the saved subtitle region with an ordered list of rectangular cutouts
  stored as normalized output coordinates. A cutout must lie inside the base
  rectangle, and share a non-zero-length segment with at least one base edge.
  Overlapping cutouts are allowed and mask as a union; a new cutout that fully
  contains an existing cutout replaces it. Cutouts may touch two adjacent edges
  (corner cut).
- Region picker: **Shift+drag** draws a cutout against the current draft. When no
  draft exists, the saved region is promoted to the draft first. Cutouts are
  dimmed and outlined; drawing a new base rectangle clears all cutouts. Saved
  cutouts are shown when the picker is reopened.
- Capture crop: the base rectangle is cropped as before, and cutout pixels are
  filled with transparent black before the frame reaches OCR. Cutouts are part of
  the region and therefore stored per game profile.
- Settings Capture page shows the saved region and the number of excluded
  pieces.
- Update the picker banner, localized strings, and documentation.

Existing `[region] x/y/w/h` configuration and profile files remain valid with an
empty cutout list. Cutouts are omitted from serialized files when empty, so no
configuration version bump is required.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `region-picker`: add cutout creation, validation, rendering, and preservation
  to the fullscreen selection surface.
- `screen-capture`: deliver the base region with cutout areas excluded from the
  frame used for OCR.
- `app-settings`: report the saved cutouts on the Capture page and describe the
  cutout gesture in picker guidance.
- `game-profiles`: persist cutouts as part of the per-profile subtitle region and
  keep older profile files readable.

## Impact

- `overglot-core`: `Region` gains cutout storage, validation, and optional
  serialization; `Region` is no longer `Copy`.
- `overglot-capture`: `crop_region` masks cutouts.
- `overglot-overlay`: picker selection state, Shift+drag input handling, and
  picker rendering.
- `overglot-settings`: global `[region]` parsing/saving and profile region
  parsing/saving with backward-compatible defaults.
- `overglot-app`: Capture page display and picker wiring.
- `overglot-i18n`: picker banner and new messages.
- Docs: `docs/region-picker.md`, `docs/capture.md`, `docs/settings.md`,
  `docs/usage.md`, and the README configuration sample.
- Tests: geometry validation and serde, crop masking, picker interaction and
  rendering, and config/profile migration.
