# Design

## Context

See `proposal.md` for motivation and `specs/` for the behavior contract. The
current implementation has one global placement pair (`below`/`above`) inside
`OverlayStyle`, `placement::anchor` chooses a non-overlapping side, and the
layer-shell overlay is click-through and recreated on style changes. Profiles
already own the subtitle region, language pair, and dialogue pacing; overlay
appearance is global. Capture is a monitor stream through the XDG portal, so a
surface drawn over the OCR region is part of the captured image unless the
compositor excludes it.

The reference session is KDE Plasma 6.8 / KWin 6.8, where KWin exposes a
writable `Window.excludeFromCapture` property and layer-shell windows are KWin
`Window` objects with the client's process id.

## Goals / Non-Goals

**Goals:**

- Add `below`, `above`, `overlay`, and `manual` placement without regressing
  the current adjacent behavior.
- Keep the passive overlay non-interactive; use a separate temporary surface
  for dragging.
- Store placement, gap, and manual coordinates per game profile while keeping
  overlay appearance global.
- Keep OCR free of translation text when the panel covers the captured region.
- Reuse the existing placement math in the live overlay and settings preview.

**Non-Goals:**

- Storing positions per output or scaling them when the resolution changes.
- Window capture, compositor-specific capture modes other than KWin exclusion,
  or a fallback that hides the panel during sampling.
- Numeric X/Y editors, edge anchors, keyboard nudging, or multiple position
  sessions.
- Changing the dialogue pacing, translation, or capture pipelines.

## Decisions

### Position becomes a core value object, separate from appearance

Add to `overglot-core`:

```rust
pub enum OverlayPlacement { Below, Above, Overlay, Manual }

pub struct ManualPosition { pub x: i32, pub y: i32 }

pub struct OverlayPosition {
    pub placement: OverlayPlacement,
    pub gap_px: i32,
    pub manual: Option<ManualPosition>,
}
```

`OverlayStyle` keeps only appearance fields. `OverlayConfig` holds
`position: OverlayPosition`, `style: OverlayStyle`, and the backend kind.
`OverlayPosition` serializes as flat `placement`, `gap_px`, `manual_x`, and
`manual_y` fields and is flattened into `[overlay]`, so the existing keys keep
working and profiles can use the same block. `OverlayRequest::new` takes the
effective position, and `PanelGeometry` keeps both values for the surface
lifetime. `Config::validate` validates the position and requires `manual` to be
present when the mode is `Manual`.

Why: placement is now profile-owned while appearance is global. Keeping both
in `OverlayStyle` would make presets, resets, and profile merging mutate the
wrong layer and would leave the request without a clear source of coordinates.

Alternative rejected: add `manual_x`/`manual_y` directly to `OverlayStyle`.
That keeps the flattening simple but mixes per-profile data into the global
style and makes "reset appearance" ambiguous.

### Placement geometry

`placement::anchor` gains two paths:

- `Overlay`: compute `x` from the region center as today; compute a vertical
  center `edge` from the region center, clamped to
  `[max_height/2, output_height - max_height/2]`. `anchored_rect` places the
  current panel at `edge - height/2`, clamped to the output. This keeps growth
  symmetric around the region and lets the maximum panel fit.
- `Manual`: use the saved `x`/`y` for the top-left, clamp `x` to
  `[0, output_width - width]` and `y` to `[0, output_height - max_height]`, and
  let `anchored_rect` place the current panel at that top edge. Growth goes
  downward.
- `Below`/`Above`: unchanged, including the non-overlap check and the
  region-facing fixed edge.

`anchored_rect` skips the `intersects(avoid)` rejection for `Overlay` and
`Manual`; all other validation stays. Add a small helper
`placement::maximum_rect` (or a method on `PanelGeometry`) so the runtime and
preview can ask whether the maximum panel can cover the OCR region before
creating an overlapping surface.

Tests cover: overlay centering and edge clamping, symmetric growth, manual
coordinates and clamping, manual growth downward, unchanged adjacent behavior,
and the existing impossible-placement cases.

### Profile schema and migration

Add an optional profile block:

```toml
[overlay]
placement = "manual" # below | above | overlay | manual
gap_px = 24
manual_x = 320
manual_y = 640
```

`manual_x`/`manual_y` are omitted unless the mode is `manual`. They are
logical output pixels.

`Profile` gains `position: Option<OverlayPosition>`:

- `None` means "use the global `overlay.placement`/`gap_px` defaults". This is
  what an older profile file loads as.
- `Profile::from_config` copies the global mode and gap but drops manual
  coordinates; if the global mode is `Manual`, the new profile starts at
  `Below`. New profiles therefore never start with an unpositionable manual
  mode.
- `Profile::apply_to` overwrites the merged config only when `Some`.
- `Profile::parse_str` treats an absent block as `None`; an invalid block emits
  warnings and falls back to the global defaults. `manual` without a coordinate
  pair becomes `Below`.
- `Profile::to_toml_string` writes the block only when `Some`.
- `SettingsController::try_update` keeps `position = None` while the effective
  position equals the global default; when a positioning control changes the
  value, it stores `Some(candidate.overlay.position.clone())` in the profile.
  The global candidate keeps its own position like `general`/`region`. An older
  profile therefore keeps using the global defaults until the user actually
  changes its position.
- Duplicate/rename use the existing profile copy path, so the optional block
  travels with it.

Migration does not rewrite files on load. The global `[overlay]` keys remain
readable by older versions; a downgrade ignores the profile block and falls
back to the global position.

Alternative rejected: bump the profile version and rewrite every file. The
section is optional and backward compatible, so a version bump would add a
migration step without a behavior benefit.

### Capture-safe overlap

The runtime only allows `overlay` mode, or a `manual` position whose
maximum-height rectangle can intersect the OCR region, after KWin capture
exclusion is confirmed.

Add a KWin bridge in `overglot-app` (shared by the runtime and the standalone
settings process):

1. Open the session bus and verify `org.kde.KWin` is present.
2. Export a small D-Bus service (`org.overglot.CaptureExclusion.p<pid>`) on a
   worker thread. It receives `Ready`, `Report`, and `Unsupported` calls from
   the script.
3. Write a temporary KWin script that embeds the current process id:
   - iterate `workspace.stackingOrder` and mark every window with that pid as
     `excludeFromCapture = true`;
   - connect `workspace.windowAdded` so recreated overlay windows are marked
     too;
   - report each marked window's geometry and whether the property exists;
   - call back to the app's D-Bus service.
4. Load and run the script through `org.kde.KWin.Scripting` with a unique
   plugin name, then wait for `Ready` and a successful `Report`.
5. On exit, and whenever the app returns to a non-overlapping placement or
   closes the positioning session, call `unloadScript`, drop the service, and
   remove the temporary file. The bridge is started lazily only for an
   overlapping panel or the positioning session, so adjacent panels remain
   visible to other screencasts.

The overlay handle gets a small extension to hold the first draw until the
runtime confirms exclusion. The sequence for an overlapping panel is:

1. Create the layer surface without a buffer (the existing first-show path
   already creates the layer before the first draw).
2. Wait for a KWin report whose geometry matches the expected panel rectangle
   and whose `excludeFromCapture` is true.
3. Release the first draw. If the report does not arrive within a short
   timeout, destroy/hide the surface and report the error.

Below/above panels do not start the bridge and stay visible to other
screencasts. The settings preview is an eframe window and is not part of this
path.

Why pid matching: KWin's `WaylandWindow::pid()` is
`surface->client()->processId()`, and layer-shell windows are KWin `Window`
objects, so a script can target the app process without guessing a caption or
resource class. The app's main process has only overlay-related surfaces; the
settings window is a separate process. For standalone positioning, the
settings process starts the same bridge for its own pid.

Alternative rejected: hide the overlay for OCR samples. It would flicker at the
1-10 fps sampling rate and still race the PipeWire frame timestamp.

Alternative rejected: switch capture to a window source. It is a much larger
capture feature, needs a new portal selection flow, and is not needed for the
KWin target.

### Positioning session

Add `overglot-overlay/src/positioner.rs`, modeled on `picker.rs`:

- `PositionRequest` carries the output, style, effective position, initial
  panel rectangle, and `PanelContent` (the latest panel, or a small sample when
  none is visible).
- `PositionSession` creates a fullscreen layer surface on the game output with
  `KeyboardInteractivity::Exclusive`, pointer and keyboard handlers, and the
  same 16 ms redraw timer as the picker.
- The panel is rendered with the normal `PanelLayout`/`TextRenderer` path at its
  maximum footprint (the configured history and line limits with representative
  entries), so the user positions the worst-case panel and the saved top edge
  stays fixed as history grows. Pressing the left button inside the panel
  starts a drag using the pointer offset; motion clamps the top-left to the
  output minus that maximum size; release keeps the position.
  Enter/double-click confirms, Esc/right-click cancels.
- A dim layer and a short instruction banner show the session state. The panel
  itself stays undimmed.
- `PositionOutcome::Confirmed(ManualPosition)` or `Cancelled` is delivered
  through `try_result`, matching the picker's polling interface.

The runtime mirrors the picker flow:

- `start_positioner` resolves the output (configured monitor, active mapping,
  or the only output), ensures KWin exclusion is ready, hides the click-through
  overlay surface, creates the session, and marks shared UI state active.
- `poll_capture` stops forwarding frames while the positioner is open, so OCR
  never sees the fullscreen session.
- `poll_positioner` on confirm calls
  `SettingsController::set_overlay_position(ManualPosition)`, which writes
  `placement = manual` and the coordinates to the active profile, then runs the
  normal settings-changed path and restores the latest panel. Cancel restores
  the panel without touching the profile.
- A control command (`position-overlay`) and a tray action start the same path.
  The settings window sends the control command when a runtime exists and
  starts a standalone session otherwise; both share the `PositionUiState`
  status/revision shape used by the picker.

`ManualPosition` is the top-left in logical output pixels. The positioner
clamps with the rendered panel size; the overlay backend clamps again with the
current actual height, so a later history growth never leaves the output.

### Settings UI

- The Position card shows four segments: `Снизу`, `Сверху`, `Поверх
  субтитров`, `Вручную`. `Вручную` is enabled only when the active profile has
  a manual position; it restores the saved coordinates. Selecting another mode
  preserves the coordinates so the user can return to them.
- The gap slider is shown/enabled only for `below`/`above`; the value is kept
  when another mode is active.
- A **Разместить на экране…** button starts the session. The card shows the
  session status and, when `manual` is active, the saved `X`/`Y`.
- The preview calls `placement::anchor`/`anchored_rect` with the effective
  position. For manual mode it draws the panel at the saved coordinates,
  clamped to the mock output, and the caption explains the clamp when needed.
- Presets keep the position. The Position group reset and the whole-section
  reset restore `below`, the default gap, and clear the manual position.
- The Overlay page indicates that positioning is per-profile; a profile switch
  reloads the controls and the preview.

### Runtime and control flow

- `ControlCommand` gains `PositionOverlay` (`position-overlay`), with the same
  async reply behavior as `PickRegion`.
- `TrayAction` gains `PositionOverlay`; the tray menu adds
  `Position overlay…` next to `Select subtitle region…`.
- `Runtime` owns `positioner: Option<Box<dyn ActivePositioner>>`,
  `positioner_state`, and the KWin bridge. `on_settings_changed` continues to
  destroy/recreate the overlay, so a new profile position or mode applies
  immediately.
- `pipeline_config` is unchanged; only overlay request construction changes.

## Risks / Trade-offs

- **KWin scripting is unavailable or disabled** → the bridge reports the
  capability as unavailable; `overlay`/overlapping `manual` positions are
  refused with an actionable error, and `below`/`above` remain fully usable.
- **The exclusion property is added after the first draw** → the first draw is
  held until the bridge confirms the matching window; on timeout the surface is
  destroyed and the error is reported.
- **Pid matching excludes other windows of the process** → the runtime process
  has only overlay/picker/positioner surfaces; the settings window runs in a
  separate process. Standalone positioning starts a bridge for that process and
  excludes its window as well, which is acceptable while positioning.
- **KWin script left behind after a crash** → it is inert after the process
  dies (no windows with that pid) and is unloaded on the next normal start by
  the unique plugin name; cleanup is also attempted on drop.
- **Overlapping panels are hidden from other screencasts while the bridge is
  active** → this is inherent to KWin's `excludeFromCapture` property. Users
  who stream or record the game should use `below`/`above`, which do not start
  the bridge; the settings help states the trade-off.
- **Absolute manual coordinates do not scale with resolution** → the backend
  clamps the panel into the output; the preview reports the clamp. Users who
  change resolution can drag the panel again.
- **Overlay mode covers the game subtitles and depends on exclusion** → the
  mode is explicitly gated, and the UI explains the requirement instead of
  silently feeding OCR.
- **Per-profile positioning changes the existing "overlay appearance global"
  contract** → appearance remains global; only placement/gap/manual coordinates
  move to the profile. The game-profiles delta states this explicitly.
- **The positioner takes keyboard focus briefly** → capture forwarding is
  paused, and the session closes on confirm/cancel/failure; the passive
  overlay remains click-through.

## Migration Plan

1. Read global `overlay.placement`/`gap_px` into `Config.overlay.position` as
   today; accept the same keys in profile `[overlay]`.
2. Existing profiles without `[overlay]` load with `position = None` and use the
   global defaults. No files are rewritten on load.
3. The first settings save of a profile writes its effective position into the
   profile block; subsequent switches use the profile value.
4. Older binaries ignore the unknown profile block and continue using the
   global position, so a downgrade is safe.
5. KWin exclusion is installed at runtime; if it cannot be installed, the app
   keeps running with adjacent placement and reports why overlapping placement
   is unavailable.

## Open Questions

None. The KWin layer-shell pid/exclusion behavior is validated by the first
implementation task; if the property is not settable on layer-shell windows,
the overlapping modes remain gated off rather than changing the approved
approach.
