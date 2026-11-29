# Proposal

## Why

The on-screen positioning session draws a large maximum-footprint outline, but its representative panel fills only the upper half of that outline: each sample slot has one line while the footprint reserves `slot_lines` per slot. The panel is also drawn at the top of the footprint even though a confirmed manual position anchors the live panel at the footprint's bottom. The preview therefore misrepresents both the size and the final placement of the overlay.

## What Changes

- Fill every sample slot of the positioning panel with `slot_lines` representative lines, so the rendered panel matches the maximum footprint that is outlined and used for clamping.
- Render the positioning panel within the footprint height and align its bottom edge with the footprint's bottom edge, matching the live manual anchor.
- Extend tests to cover the filled preview content and the preview frame geometry.
- Update the overlay documentation to describe the corrected preview.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `subtitle-overlay`: the on-screen positioning session's representative panel must fill the outlined maximum footprint and share its bottom edge, rather than occupying only the top portion.

## Impact

- `crates/overglot-overlay/src/positioner.rs` — sample panel construction, panel rendering bound, and frame placement.
- `crates/overglot-overlay/src/positioner.rs` tests and `docs/overlay.md` / `docs/settings.md`.
