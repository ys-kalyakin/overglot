# Design

## Context

See `proposal.md` for the user-visible problem. The current code has three coupled pieces:

- `overlay::placement::anchor` turns `OverlayPosition` into a `PanelAnchor`. For `manual` it stores the saved top-left as `edge`, and `anchored_rect` treats that edge as the panel's top edge.
- `overlay::backend::PanelGeometry` chooses the anchor from the maximum panel height and then places the actual compact height against it.
- `overlay::positioner` draws the maximum footprint, saves its top-left, and the settings page edits the active profile's `OverlayPosition`.

The active profile's `position: Option<OverlayPosition>` is merged over the global `[overlay]` defaults. A profile with a stored manual position therefore wins over a global `above`/`below` change; the docs say this, but the settings page does not show which source is in effect.

## Goals / Non-Goals

**Goals:**

- Keep the newest line at the screen position where the user left the bottom of the maximum footprint in the positioning session.
- Make manual growth upward, matching `above` and the "newest at the bottom" dialogue order.
- Make the effective position source obvious and offer a safe reset to global defaults.
- Preserve existing config and profile files without a version bump.

**Non-Goals:**

- Changing `below` growth (it stays top-anchored and grows downward) or `overlay` centering.
- Changing the per-profile position ownership model or making global edits silently rewrite profiles.
- Adding numeric coordinate editors, keyboard nudging, or new placement modes.
- Reworking capture exclusion; the maximum rectangle is still what decides overlap.

## Decisions

### Manual mode anchors the bottom of the maximum footprint

`PanelAnchor.edge` for `manual` becomes the **bottom** edge of the maximum footprint: `manual_y.clamp(0, output_height - max_height) + max_height`. `anchored_rect` computes `y = edge - actual_height` for `manual` as it already does for `above`. The saved `manual_y` remains the top-left of the maximum footprint, so existing profile files keep their meaning and the positioner's saved coordinate is unchanged.

Why: the positioning session draws the maximum footprint and the user places its bottom line. Anchoring the compact panel by that same bottom edge means confirmation does not move the current line, and adding history grows the panel upward within the already-placed footprint. `maximum_rect` and overlap detection are unchanged because when `actual_height == max_height`, `y == manual_y`.

Alternative rejected: draw the compact panel in the positioning session and save its top-left. History growth would still push the newest line downward, which is the reported problem.

Alternative rejected: add a separate `manual_bottom` field and a config version bump. It duplicates the coordinate and forces migration for no user-visible gain.

### Keep the existing profile override model, expose its source

Profile precedence does not change: an active profile's stored position still wins over the global `[overlay]` defaults, and switching profiles applies that profile's position. `SettingsController` gains read-only accessors for the active profile's override and the global position, plus `clear_overlay_position_override()`. Clearing sets `profile.position = None`, validates and saves that profile, then recomputes the merged config. It does not touch the global file or other profile fields. This makes the global `above`/`below` choice effective only after the user explicitly asks for it.

Alternative rejected: make a global placement edit overwrite every profile. It would destroy per-game positions and make accidental global edits destructive.

Alternative rejected: let the global position win whenever it changed. That would contradict the per-profile model and make a profile switch appear to ignore its own saved position.

Alternative rejected: preserve manual coordinates across the clear. There is no separate profile field for them today; adding one is a schema change outside this fix. The clear action is explicit and its help text says the saved manual coordinates will be removed.

### The settings page shows the source next to the controls

The Position card reads the controller's saved profile override and global position, not the draft, so it describes what is currently effective. It shows a profile-override label with the mode, gap, and manual coordinates, or a global-defaults label. The clear action calls the controller directly, updates the draft's position to the merged global value, and sends `SettingsChanged`; the normal runtime reload then recreates the overlay and applies it live.

The existing mode controls keep writing to the draft and auto-saving into the active profile. A regression test covers switching from a stored manual override to `above` and reloading.

## Risks / Trade-offs

- **Existing manual positions move downward** → They are interpreted as the top-left of the maximum footprint, which is also what the positioner saved. The compact panel now sits at the footprint's bottom. Document the change in `docs/overlay.md`, `docs/settings.md`, and the README; users can re-place the panel if they want a different bottom edge.
- **Clearing the override loses manual coordinates** → The action requires an explicit click and the help text states the loss. The user can place the panel again; no profile file becomes invalid.
- **The source label can lag the draft** → It reflects the saved profile; the mode controls still auto-save after the standard delay. No behavioral change is needed.
- **`PanelAnchor.edge` now means different things per side** → Update the doc comment and add a table-driven placement test so a future change cannot silently regress the manual bottom edge.
- **Positioner and live panel could drift** → Both call `placement::anchor`/`anchored_rect`; add a test that uses the same maximum footprint and asserts the confirmed bottom edge equals the live bottom edge.

## Migration Plan

1. Land the placement math and tests first; existing profile files need no rewrite.
2. Add the controller/UI source and clear action; the merged config falls back to global values immediately.
3. Update docs and verify a profile with a manual block can switch to `above`, clear the override, and follow a later global change.
4. Rollback is a code revert: the stored `manual_x`/`manual_y` values remain valid under the old top-left interpretation, so no data repair is needed.
