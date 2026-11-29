# Proposal

## Why

The overlay can only be placed directly below or above the captured subtitle
region, always centered on it, and it may never intersect that region. Games
whose subtitles are not near the top or bottom edge, or whose UI leaves no free
space on either side, cannot get a readable panel: below/above either lands on
other HUD elements or fails placement entirely. Users need to put the panel
over the subtitles or drag it to a spot that fits the game, and that spot must
be remembered per game profile.

## What Changes

- Add overlay placement modes `below`, `above`, `overlay`, and `manual`.
  - `overlay` centers the panel on the captured subtitle region and allows it
    to cover that region.
  - `manual` places the panel at absolute logical output coordinates stored in
    the active profile.
- Add an on-screen positioning session: a temporary fullscreen layer-shell
  surface on the game output that draws the panel and lets the user drag it
  with the left mouse button. Enter or a double-click confirms; Esc or a
  right-click cancels. The result is stored as the active profile's manual
  position, and the profile switches to `manual` placement.
- Start the positioning session from the Overlay settings page and from the
  tray. The settings window shows the session status and the saved coordinates.
- Move positioning out of global appearance into the active profile: placement
  mode, gap, and manual coordinates become profile-owned. The global
  `overlay.placement` and `overlay.gap_px` values remain documented defaults for
  new profiles and for existing profiles that have no saved positioning yet.
- Persist an optional `[overlay]` block in profile TOML with `placement`,
  `gap_px`, and, when the mode is `manual`, `manual_x`/`manual_y` in logical
  output pixels. Existing profiles without the block keep using the global
  defaults until positioning is edited.
- Exclude an overlapping overlay (and the temporary positioning surface) from
  monitor capture through KWin's `excludeFromCapture` window property. This is
  required because a panel placed over the OCR region would otherwise be
  captured and would feed its own translation back into OCR. The exclusion is
  active only while overlap is needed, so `below` and `above` panels remain
  visible to other screencasts. When the compositor cannot exclude the surface,
  overlapping placement is refused with an actionable error; `below` and
  `above` keep working.
- Update the Overlay settings page: a placement mode selector, a gap control
  only for `below`/`above`, the manual coordinates and a **Place on screen**
  action, and a live preview for every mode.
- Add a tray action that opens the positioning session.
- Add tests for placement geometry, profile persistence and migration, drag
  clamping, capture-exclusion gating, preview, and runtime/settings flow.
- **BREAKING** (profile schema): profile files may now contain `[overlay]`
  positioning. Reading older profiles without it remains supported.
- **BREAKING** (internal API): `OverlayPlacement` gains `overlay` and `manual`;
  placement and gap move from `OverlayStyle` into a new `OverlayPosition` that
  travels with `OverlayRequest`. Existing overlay tests and call sites must be
  updated.

Out of scope:

- Positioning by keyboard, numeric X/Y fields, edge anchors, or per-output
  stored positions. Manual coordinates are absolute for the game output and are
  clamped when the output size changes.
- Window capture as a substitute for monitor capture.
- Capture-exclusion support for compositors other than KWin. Unsupported
  compositors keep the current non-overlapping behavior.
- Multiple simultaneous positioning sessions.

## Capabilities

### New Capabilities

(none)

### Modified Capabilities

- `subtitle-overlay`: placement gains the `overlay` and `manual` modes with
  their intersection rules, anchors during panel growth, coordinate clamping,
  drag-session behavior, and the requirement that a panel which may intersect
  the OCR region is excluded from capture.
- `app-settings`: the Overlay page gains placement-mode controls, per-profile
  manual coordinates, a **Place on screen** entry point with status, preview
  support for every mode, and a tray action.
- `game-profiles`: positioning (mode, gap, manual coordinates) becomes a
  profile-owned override with persistence, migration from global defaults,
  duplication, rename, and switch behavior.
- `screen-capture`: coordinate mapping now serves both adjacent and
  overlapping overlay placement, and the captured OCR region must remain free
  of translation text when the overlay is excluded from capture.
- `desktop-integration`: the system detects and uses KWin capture exclusion for
  overlay surfaces and reports an actionable failure when overlapping placement
  cannot be made capture-safe.

## Impact

- **Core:** `crates/overglot-core/src/overlay.rs` — `OverlayPlacement` variants,
  new `OverlayPosition`/`ManualPosition`, `OverlayStyle` split,
  `OverlayRequest` carrying the position, validation.
- **Overlay:** `crates/overglot-overlay/src/placement.rs` — placement geometry
  for all modes; `backend.rs` — request/geometry wiring; new
  `positioner.rs` — fullscreen drag session modeled on `picker.rs`.
- **Settings:** `crates/overglot-settings/src/config.rs` — parse/serialize
  `[overlay]` position, defaults, validation; `profile.rs` — profile
  `[overlay]` block, migration and copy semantics; `controller.rs` — merged
  effective position and saving a picked position.
- **Capture:** `crates/overglot-capture/src/mapping.rs` — logical region
  geometry for adjacent and overlapping placement.
- **App:** runtime overlay creation and capture-exclusion gating; new control
  command and tray action; settings Overlay page and preview; profile-switch
  path applies the new position.
- **Desktop integration:** a small KWin bridge that marks the application's
  overlay windows as excluded from capture via KWin scripting, with a
  capability probe and cleanup on exit.
- **Docs:** `README.md`, `docs/settings.md`, `docs/capture.md`,
  `docs/usage.md` describe the modes, per-profile storage, drag controls, and
  the KWin capture-exclusion requirement.
- **Dependencies:** no new runtime dependency is expected beyond the existing
  D-Bus stack; KWin scripting is reached through the session bus.
