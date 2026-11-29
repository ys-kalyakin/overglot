# Tasks

## 1. KWin capture exclusion

- [x] 1.1 Write a KWin scripting spike that sets `excludeFromCapture` on a layer-shell surface of the test process and captures the output through the portal. Record the script, commands, and observed clean OCR frames in `docs/spikes/kwin-capture-exclusion.md`; verify the captured region contains no overlay text.
- [x] 1.2 Add the `zbus` dependency and a KWin bridge module in `crates/overglot-app` with a session-bus connection, a per-process D-Bus callback service, generated KWin script, unique plugin name, and unload/cleanup path. Verify with unit tests for script contents, service name, and timeout behavior using a fake transport.
- [x] 1.3 Add capability state (`Unavailable`, `Ready`, `Failed`) and a first-draw gate to the overlay handle: create the layer surface without a buffer and wait for the KWin report matching the expected panel rectangle. Verify with an overlay backend unit test that no buffer is drawn before confirmation and that a timeout destroys the surface.
- [x] 1.4 Report the capture-exclusion capability in application diagnostics/logging and add a test that an unsupported compositor produces an actionable message. Verify `cargo test -p overglot-app kwin`.

## 2. Core position model and geometry

- [x] 2.1 Add `OverlayPlacement::{Overlay, Manual}`, `ManualPosition`, and `OverlayPosition`; move `placement`/`gap_px` out of `OverlayStyle`; make `OverlayRequest` carry the effective position and validate it. Verify `cargo test -p overglot-core`.
- [x] 2.2 Implement `overlay` and `manual` geometry in `crates/overglot-overlay/src/placement.rs`, including center anchoring, manual top-left clamping, overlap allowance, and unchanged `below`/`above` behavior. Verify `cargo test -p overglot-overlay --test placement`.
- [x] 2.3 Add a helper that returns the maximum panel rectangle and whether it intersects the OCR region, for runtime capture-exclusion gating and preview. Verify unit tests for intersection and non-intersection cases.
- [x] 2.4 Update `PanelGeometry` and the layer-shell backend to use `OverlayPosition` and the new placement signatures. Verify the existing backend tests plus a new overlay/manual geometry test.
- [x] 2.5 Update overlay examples (`overlay-demo`, `overlay-bench`), shared test fixtures, and the fake backend to construct `OverlayPosition`; verify `cargo check --workspace --all-targets`.

## 3. Configuration and profiles

- [x] 3.1 Extend `OverlayConfig` and `RawOverlay` to parse and serialize `placement`, `gap_px`, and optional `manual_x`/`manual_y`; apply documented defaults and validation, including the manual-without-coordinates fallback. Verify `cargo test -p overglot-settings config`.
- [x] 3.2 Add the optional `[overlay]` block to `Profile` with parse, serialize, merge, new-profile defaults, and duplicate/rename behavior. Verify profile round-trip, missing-block, and invalid-coordinate tests in `crates/overglot-settings/src/profile.rs`.
- [x] 3.3 Update `SettingsController` so a profile stores a position only when it differs from the global defaults, global defaults stay global, `set_overlay_position` saves mode plus coordinates, and profile selection re-merges the position. Verify controller tests for save, switch, unchanged defaults, and invalid values.
- [x] 3.4 Document the per-profile `[overlay]` schema and migration behavior in `README.md` and `docs/settings.md`, and verify the documented example TOML parses with a new test or a documented command.

## 4. On-screen positioning session

- [x] 4.1 Add `positioner.rs` to `overglot-overlay` with a pure drag/confirm/cancel state machine, pointer offset tracking, and output clamping. Verify unit tests for drag, edge clamping, confirm, and cancel.
- [x] 4.2 Implement the fullscreen layer-shell session with rendering, pointer and keyboard handlers, instruction banner, and `try_result`/`cancel` lifecycle. Verify with session tests plus a manual KWin smoke test.
- [x] 4.3 Render the panel at its maximum history footprint in the session and test that the drawn rectangle matches the requested position and clamping uses that footprint. Verify `cargo test -p overglot-overlay positioner`.
- [x] 4.4 Document the drag controls and single-session behavior in `docs/settings.md`, and verify the text matches the implemented keys and buttons.

## 5. Runtime, control channel, and tray

- [x] 5.1 Add `ControlCommand::PositionOverlay` and `TrayAction::PositionOverlay` with encode/parse and menu wiring. Verify control and tray unit tests.
- [x] 5.2 Add runtime `start_positioner`/`poll_positioner` with output resolution, shared UI state, duplicate-session rejection, and save-on-confirm through `set_overlay_position`. Verify runtime tests with a fake positioner.
- [x] 5.3 Pause frame forwarding while the positioner is open and restore the latest panel on confirm, cancel, and failure. Verify a runtime test that OCR receives no frames during the session.
- [x] 5.4 Start the KWin bridge lazily for overlapping panels and the positioning session, stop it when returning to adjacent placement, wait for capture-exclusion confirmation before the first draw, and report an actionable error when unavailable. Verify runtime tests for allowed overlap, refused overlap, and cleanup on mode change.
- [x] 5.5 Apply a new position after profile switch and `SettingsChanged`, recreating the overlay with the merged position. Verify the profile-switch runtime test.
- [x] 5.6 Document the tray action, runtime behavior, and capture-exclusion requirement in `docs/usage.md` and `docs/capture.md`; verify the documented commands and labels exist.

## 6. Settings UI and preview

- [x] 6.1 Add the four-mode Position card, gap enabled only for adjacent modes, manual coordinate readout, per-profile indication, and the place-on-screen button/status. Verify with `cargo check -p overglot-app` and a manual settings-window check.
- [x] 6.2 Update the preview to render `overlay` and `manual` positions through the same placement functions, clamp manual coordinates to the mock output, and show a caption when clamped. Verify preview tests for all four modes.
- [x] 6.3 Add shared positioning state, runtime control-command flow, and standalone `PositionSession` start/poll in the settings process. Verify settings tests for confirm, cancel, and unavailable output.
- [x] 6.4 Update presets and section resets so they preserve position on preset apply and clear manual coordinates on the Position/whole-section reset. Verify preset and reset tests.
- [x] 6.5 Document the new Overlay controls, preview behavior, and per-profile positioning in `docs/settings.md`; verify the labels match the UI strings.

## 7. Integration verification

- [x] 7.1 Run `cargo fmt --check`, `cargo check --workspace --all-targets`, and `cargo test --workspace`; fix all failures.
- [ ] 7.2 Run a manual KWin end-to-end check: select `overlay`, confirm the panel covers the subtitles while OCR still receives only game text; drag a manual position in two profiles, switch profiles, and confirm each position is restored.
- [x] 7.3 Check `README.md`, `docs/settings.md`, `docs/usage.md`, `docs/capture.md`, and the new spike note for stale statements about global-only placement or unavoidable overlap.
- [x] 7.4 Run `openspec validate add-overlay-positioning-modes --strict` and confirm every delta spec and scenario is valid.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived specs contain the updated placement, capture-exclusion, and per-profile positioning requirements.
