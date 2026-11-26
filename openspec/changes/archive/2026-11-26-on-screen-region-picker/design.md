# Design

## Context

See `proposal.md` for motivation and the delta specs for required behavior.

The current picker is pure state plus an egui texture inside the settings window. The runtime publishes every full frame through `SettingsHandles.preview`; settings downscales it, draws the saved and draft rectangles, and `still.rs` provides a Spectacle screenshot fallback. The region itself is already normalized and persisted by `SettingsController::set_region`.

The overlay crate already has the required Wayland plumbing: SCTK 0.21.1 with `calloop`, `xkbcommon`, layer-shell, `wl_shm`, output discovery, `TextRenderer`, and `copy_argb`. The layer-shell spike proved that an `Overlay`-layer surface renders above a fullscreen game and that an empty input region makes it click-through; the picker intentionally does the opposite and takes input. Keyboard interactivity, a transparent fullscreen buffer, and focus restoration after closing are not covered by that spike and need manual validation on KDE.

## Goals / Non-Goals

**Goals:**

- A modal, fullscreen, live-dimmed selector on the game output that needs no capture permission, portal session, or saved frame.
- Normalized selection with the existing minimum-size rules, a visible previous region, and explicit confirm/cancel.
- One picker owner per process, with settings, first-run, tray, and CLI all routed through it.
- Remove the preview/still code paths and their dependencies cleanly.

**Non-Goals:**

- Freezing the game frame, magnifier, pixel readout, window-based selection, or selecting multiple outputs at once.
- Changing the capture portal flow, the region schema, or overlay placement rules.
- Supporting X11, wlroots, or compositors without layer-shell.

## Decisions

### 1. Implement the picker in `overglot-overlay`

Add `crates/overglot-overlay/src/picker.rs` with two layers:

- a pure `SelectionState` (previous region, drag start, draft, message, confirmation/cancellation) with unit tests;
- a Wayland session that owns one fullscreen layer surface and returns `PickerOutcome::{Confirmed(Region), Cancelled}` or `PickerError`.

A thin blocking entry point is used by the CLI, while the runtime and standalone settings use a `PickerSession` handle with a result channel. The Wayland work runs on a dedicated `overglot-region-picker` thread with its own connection and calloop loop, mirroring `LayerShellOverlayBackend`.

Alternatives rejected:

- New crate: the picker reuses output discovery, text rendering, ARGB conversion, and SCTK setup; a separate crate would duplicate or expose internals for no isolation benefit.
- egui/eframe overlay: eframe cannot create an `Overlay`-layer click-through surface, and nesting an event loop inside settings would block the main settings window.

### 2. Fullscreen ARGB layer surface with live composition

Create a layer surface on the target output with:

- `Layer::Overlay`;
- all four anchors and size `(0, 0)` so the compositor supplies the full output size;
- `KeyboardInteractivity::Exclusive` (keyboard works immediately, Esc/Enter do not need a pointer click);
- no input region override (the default full-surface region receives pointer events);
- no opaque region, so the ARGB buffer composites over the live game.

The buffer uses `wl_shm::Format::Argb8888` with premultiplied RGBA and `set_buffer_scale(round(scale))`, matching the dialogue overlay. A `configure` event establishes the logical surface size; physical pixels are `logical * scale`.

Drawing is event-driven, not animated:

- fill the surface with a translucent black dim (about 55%);
- clear the pixels inside the draft rectangle so the selected subtitle area shows the live game at full brightness;
- draw a 2 px yellow draft border and a 1 px white outline for the saved region;
- blit a small opaque instruction banner at the top center using `TextRenderer::render` with a picker-specific `OverlayStyle` (`Drag over the subtitle area · Enter or double-click: confirm · Esc or right-click: cancel`);
- reuse one shm buffer/pixmap per surface size and redraw on configure, pointer motion, and state changes.

`wl_shm` buffers for 4K are large (about 33 MB). Reusing the buffer and repainting only on input events keeps this acceptable; allocating per motion event would not be.

### 3. Pure selection state with normalized coordinates

`SelectionState` mirrors the old `RegionPicker` state machine but no longer depends on a preview `Frame`:

- `begin(x, y)`, `drag(x, y)`, `end()`;
- pointer positions are surface-local logical coordinates divided by the configured logical size, then clamped and quantized;
- click-without-drag produces no draft; a new drag replaces the draft;
- `confirm` validates through `Region::to_pixel_rect(validation_width, validation_height)`;
- `cancel` keeps the previous region;
- the saved region is retained for the reference outline and replaced only on success.

The validation basis is the active capture stream size when known (runtime path), otherwise the physical output size (`round(logical * scale)`). This keeps the 32x16 px minimum meaningful for both captured frames and pre-capture selection. Resolution reconfiguration does not discard the draft or saved region because both are normalized.

Alternatives rejected: validating on the logical surface size would let a region be large enough on screen but too small in a 2x capture buffer.

### 4. Resolve the target output before starting the surface

`PickerRequest` carries an `OutputInfo` and the validation basis. The picker only locates the matching `wl_output` by connector name and fails if it is absent, so output policy stays in the app.

Resolution order:

1. `capture.output` when set;
2. the output of the active `GeometryMapping`;
3. the only enabled output, when there is exactly one;
4. otherwise `PickerError::OutputUnavailable` with a message asking the user to choose the game monitor.

If `capture.output` names a missing monitor, the picker fails instead of silently switching outputs. Standalone selection uses the same order without step 2. `capture.output` is not modified by the picker. Wayland does not expose a primary-output concept, so refusing to guess avoids drawing the picker on the wrong monitor; no KScreen probe is needed.

### 5. One picker owner per process

- **Running app:** the runtime owns `Option<PickerSession>` and is the only code that starts a picker. Settings sends `UiCommand::PickRegion` after flushing its draft; tray and control commands call the same runtime method. A second request while a session is active is ignored, so there is never a second fullscreen surface.
- **Standalone `overglot settings` (no running instance):** settings owns the session and saves the result itself. There is no runtime or tray in this process.
- **Standalone `overglot pick-region`:** the command blocks on the picker and saves the result itself.

For the embedded settings window, `SettingsHandles` gains a shared `PickerUiState { active, revision, status }`. The runtime updates it when the picker opens and finishes. Settings polls it in its update loop, shows the status, and on a revision change reloads the config and copies only `region` and `setup.region_confirmed` into the draft, preserving unrelated unsaved edits.

### 6. Suppress the pipeline while the picker is open

While `picker.is_some()`:

- `poll_capture` skips cropping frames and feeding the pipeline, so the picker itself is never OCR input;
- `show_overlay` records the latest panel but does not display it, and `hide_overlay`/`destroy_overlay` clear that record;
- the dialogue overlay is hidden when the picker starts.

On close, the recorded panel is shown again if it is still current; a confirmed region then triggers the existing `on_settings_changed` path (cache/overlay recreation, calibration, pipeline refresh). The user's paused state is untouched, and picker activity does not change the tray status.

### 7. Save and refresh

On confirm:

- runtime: `SettingsController::set_region(region)`, then `on_settings_changed()`, then bump `PickerUiState.revision` with "region saved"; `setup.region_confirmed` is set by `set_region`;
- standalone settings: `set_region`, update the draft fields, and show "saved";
- standalone CLI: `set_region` and print the saved fractions.

On cancel or any error: no config write, previous region preserved, status/error reported through the initiating surface (settings, tray log, or CLI exit message). `overglot pick-region` forwards `ControlCommand::PickRegion` when the socket is live; cancellation is not an error.

### 8. Remove the old path

Delete:

- `RegionPicker` and its tests in `overglot-settings`;
- `SettingsHandles.preview`, the runtime preview publication, settings texture upload/downscale code, and the `egui::TextureHandle` path;
- `still.rs`, `capture_output_still`, the **Take still screenshot** button, and `overglot still-once`;
- the app's `image` dependency (OCR keeps its own).

No Spectacle or KScreen helper remains.

## Risks / Trade-offs

- **KWin may treat a fullscreen layer surface differently from the spiked strip** → Manual verification on Plasma 6.8.3 covers transparency, keyboard exclusive focus, Esc/Enter, pointer capture, and focus returning to the game. If keyboard grab fails, double-click and right-click still provide pointer-only operation.
- **Taking keyboard focus can make a fullscreen game pause or lose focus** → This is expected modal behavior; the game usually keeps its last frame visible, and the picker must be short-lived. Closing releases keyboard interactivity.
- **Large transparent buffers on 4K** → Reuse one shm buffer per size and repaint only on configure/input; no animation timer. This keeps memory flat and avoids per-motion allocation.
- **Multiple outputs with no configured monitor and no capture mapping** → Refuse to guess and ask the user to choose the **Game monitor**, so the picker never opens on the wrong screen.
- **Pre-capture minimum validation uses physical output pixels; a portal that downscales below it could later make the region too small** → The normal portal stream is at least the logical size; if calibration later rejects the region, the existing pipeline error is reported and the user can reselect. A dedicated calibration-time prompt is out of scope.
- **Removing `still-once` is a CLI breaking change** → Document it and keep `pick-region` as the replacement; the config schema is unchanged, so no migration is needed.
- **Layer-shell unavailable now blocks setup instead of falling back** → This is the chosen behavior; the error names the missing capability and the previous region stays usable.

## Migration Plan

No config migration: `[region]` and `setup.region_confirmed` are unchanged. Existing users keep their region and can re-pick it from settings, the tray, or the CLI. Deployment is a normal binary update; `still-once` and Spectacle/KScreen-only runtime requirements are removed from docs. Rollback is a code revert; the config written by the new version remains valid for the old version.

## Open Questions

None. Focus restoration and compositor behavior are verification items, not design choices.
