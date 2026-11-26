# Proposal

## Why

Choosing the subtitle area on a scaled-down preview inside the settings window is imprecise and forces the user to switch attention between the settings window and the game. Users already see the exact subtitle position on the game monitor; selection should happen there, directly over the live game.

## What Changes

- Add a fullscreen on-screen region picker that opens on the game monitor, dims the live game, and lets the user drag the subtitle rectangle directly over the game.
- Select with the pointer; confirm with Enter or a double-click; cancel with Esc or a right-click. The previous region stays visible as a reference outline.
- Keep the region normalized (`x/y/w/h` in `0..=1`) and enforce the existing minimum size against the capture stream when available, otherwise the physical output size.
- Do not require capture permission or a captured frame: the picker is a transparent layer-shell surface, so it also works during first-run before the portal grant and while capture is stopped.
- Hide the dialogue overlay and stop feeding frames to OCR while the picker is open; restore the latest panel afterwards.
- Launch the picker from settings and the first-run checklist, from a new tray item, and from a new `overglot pick-region` command (forwarded to a running instance when present).
- **BREAKING**: remove the embedded preview-based picker, the live-preview publication to settings, the **Take still screenshot** action, and the `overglot still-once` command. If layer-shell is unavailable, selection fails with an explanatory error and the previous region is kept.
- Save the picked region and mark `setup.region_confirmed` on confirm; cancellation never changes the saved region.

## Capabilities

### New Capabilities

- `region-picker`: fullscreen interactive subtitle-region selection over the live game monitor, including input, confirmation/cancellation, output targeting, validation, and failure behavior.

### Modified Capabilities

- `app-settings`: the region picker moves out of the settings window; settings and the first-run checklist trigger on-screen selection, show its status, and no longer render a captured-frame preview. The tray gains a region-selection action.
- `screen-capture`: subtitle-region selection is performed on the live output rather than on a captured frame, and still works without an active capture session or portal permission.

## Impact

- New picker implementation in `overglot-overlay` (layer-shell surface, `wl_shm` rendering, pointer and keyboard input, text instructions) plus pure selection state and tests.
- Runtime: picker lifecycle, output resolution, suppression of OCR frames and dialogue overlay while picking, config save and pipeline refresh on confirm.
- Settings UI: remove `RegionPicker`, preview frame/texture sampling, and the Spectacle still path; add picker status and launch action.
- CLI, control socket, and tray: add `pick-region`; remove `still-once`.
- Dependencies: drop the app's `image` dependency and the Spectacle/`kscreen-doctor` runtime requirements used only by the still fallback; add no new external runtime dependency (SCTK already includes seat/xkbcommon).
- Docs and specs updated for the new flow.
