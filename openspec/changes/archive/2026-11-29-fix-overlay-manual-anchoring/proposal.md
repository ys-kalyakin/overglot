# Proposal

## Why

The on-screen positioning session shows the panel at its maximum footprint, but the compact live panel in `manual` mode is anchored by that footprint's top-left corner. The newest line therefore jumps upward after confirmation, and as history grows the panel expands downward instead of keeping the newest line at the placed bottom. The active profile is authoritative by design, but the Overlay page does not show that a saved `manual` position keeps control over the global `above`/`below` defaults, so a mode change or a profile switch can look like it was ignored.

## What Changes

- Anchor `manual` placement by the **bottom edge of the maximum footprint** instead of its top edge. The saved coordinate remains the top-left of the maximum footprint, so existing profile files stay valid; the live panel's bottom edge stays at that footprint's bottom and the panel grows upward as history is added.
- Make the positioning session and the live overlay share that anchor, so the newest line stays where it was dragged and confirmation does not move it.
- Show the effective placement and its source in the Overlay page (active profile override versus global defaults). The active profile remains authoritative; clearing its override, including its saved manual coordinates, is an explicit action that hands control back to the global `above`/`below` defaults.
- Add regression coverage for manual growth, `above` growth, mode changes from `manual`, and profile-override reset.
- Update the overlay, settings, and profile documentation.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `subtitle-overlay`: manual placement becomes bottom-anchored on the maximum footprint and grows upward; the positioning session uses the same anchor.
- `app-settings`: the Overlay page shows whether the effective position comes from the active profile or global defaults and can clear the profile override; mode changes continue to apply live.
- `game-profiles`: a profile's overlay-position override can be cleared to remove its placement, gap, and manual coordinates and fall back to the global placement and gap.

## Impact

- `crates/overglot-overlay/src/placement.rs`: manual `PanelAnchor`/`anchored_rect` math and tests.
- `crates/overglot-overlay/src/backend.rs`: `PanelGeometry` uses the existing anchor with the new manual edge; geometry tests.
- `crates/overglot-overlay/src/positioner.rs`: initial manual placement and growth preview stay aligned with the live anchor.
- `crates/overglot-settings/src/controller.rs` and `crates/overglot-app/src/settings_ui/overlay.rs`: effective-position source, clear-override action, and live mode changes.
- `crates/overglot-app/src/runtime/services.rs`: diagnostics for the effective position and source.
- `docs/overlay.md`, `docs/settings.md`, `docs/usage.md`, `README.md`: manual-anchor semantics and profile-override behavior.
- No new dependencies. Existing `manual_x`/`manual_y` files remain readable without a version bump.
