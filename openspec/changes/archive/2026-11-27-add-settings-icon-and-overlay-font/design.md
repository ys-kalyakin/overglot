# Design

## Context

See `proposal.md` for motivation. Two current constraints shape the approach:

- `run_settings` passes `"Overglot settings"` as the eframe app name and does not set a viewport `app_id` or icon. eframe copies the app name into `app_id`, so KDE Wayland cannot match `overglot.desktop` and shows its generic Wayland fallback. winit ignores window icons on Wayland, so an embedded icon alone cannot fix the titlebar there.
- `OverlayStyle` is the single appearance type passed to the overlay renderer, the settings preview, presets, and the `[overlay]` config section via `serde(flatten)`. `TextRenderer` currently hard-codes `Family::SansSerif` in both shaping paths.

`cosmic-text 0.19` re-exports `fontdb`, so installed families can be enumerated and queried without a new dependency. `eframe 0.37` already decodes PNGs for window icons.

## Goals / Non-Goals

**Goals:**

- One stable desktop identity for every settings-window entry point, with the existing Overglot artwork as the icon.
- A device-local font family preference that flows through the existing draft, auto-save, preview, and live-overlay paths.
- Deterministic fallback when a saved family disappears or lacks glyphs.

**Non-Goals:**

- Runtime installation of desktop entries or icons.
- Font weight/style, letter spacing, font-file import, or per-slot families.
- Changing the tray icon or the egui UI font.

## Decisions

### 1. Set an explicit app id and embedded icon

Add a small `settings_viewport()` helper that builds the `ViewportBuilder` with:

- `.with_app_id("overglot")` — the same identifier as `packaging/overglot.desktop`, the tray id, and the X11 binary name.
- `.with_icon(...)` from an embedded 256×256 PNG decoded with `eframe::icon_data::from_png_bytes`.
- The existing title and size settings.

Add `StartupWMClass=overglot` to `packaging/overglot.desktop`. Install the system hicolor `index.theme` into the user-local tree, force `gtk-update-icon-cache`, and rebuild the KDE service cache in `packaging/install.sh`; without the index and a forced cache refresh, KDE can keep resolving the app id but not find the new `overglot` icon until a session restart.

Alternatives considered:

- Only embedding an icon: rejected because winit ignores it on Wayland and the reported problem is Wayland-specific.
- Only setting the app id: rejected because X11 and icon-capable platforms would keep the egui default icon.
- Writing `overglot.desktop` at runtime: rejected as surprising, duplicated packaging logic, and outside normal XDG installation expectations.

### 2. Embed a PNG generated from the canonical SVG

Commit `crates/overglot-app/assets/overglot.png`, generated from `packaging/icons/hicolor/scalable/apps/overglot.svg` with ImageMagick (256×256, transparent background). The SVG remains the packaging source of truth; the PNG exists only because the runtime icon API needs raster RGBA and no SVG rendering dependency is justified.

### 3. Model the font as an optional style field

Add `font_family: Option<String>` to `OverlayStyle` with default `None`. Because `OverlayConfig` flattens the style, it serializes as `overlay.font_family`. `None` means the system sans-serif default; `Some(name)` names a concrete family.

Parsing and validation:

- `RawOverlay` gains `font_family: Option<String>` so missing keys stay backward compatible.
- The loader trims the value; empty or whitespace-only becomes `None`; an over-long value, control characters, or an empty explicit value produces a warning and falls back to `None`.
- `OverlayStyle::validate` enforces a 128-character maximum and rejects control characters or `Some("")` so `save` cannot write an unusable value.
- `None` is omitted from TOML, keeping the generated config clean.

Alternatives considered:

- `String` with an empty-string sentinel: rejected because empty and "missing" become indistinguishable in validation and the UI.
- A separate `OverlayConfig` field: rejected because the renderer and preview both consume `OverlayStyle`; keeping the family in the style makes live updates and preview invalidation automatic.

### 4. Enumerate families once from `fontdb`

Add `overglot_overlay::layout::font_families() -> &'static [String]` backed by a `OnceLock`. It builds a `FontSystem`, walks `db.faces()`, collects family names, deduplicates case-insensitively, and sorts case-insensitively. The settings window displays a System option plus this list. The list is cached for the process because font installation during a session is rare.

Rejected alternatives: shelling out to `fc-list` (external process, parsing, inconsistent with cosmic-text) and using egui's font list (the overlay does not render with egui fonts).

### 5. Resolve the family before shaping

`shape` and `shape_fitted` take a `Family<'_>` instead of a hard-coded family. For each render the renderer asks `fontdb` whether the requested family exists; if not, it uses `Family::SansSerif`. When the family exists, it uses `Family::Name(name)`, and cosmic-text's built-in fallback covers individual missing glyphs. This keeps a missing family from silently selecting an unrelated face while preserving CJK/Cyrillic glyph fallback.

The existing `TextRenderer` instance stays reused, so changing family does not rebuild the `FontSystem` or `SwashCache`.

### 6. Searchable picker in the Text card

The Text card gets a `ComboBox` with a filter text field, because a typical Linux system exposes hundreds of families. The app stores the filter string in `SettingsApp`. The saved family is always shown, even when absent from the installed list, with a help line explaining that a fallback is active. Selecting a value sets `font_family`, which marks the draft dirty and lets the normal debounce save it.

The live preview already compares the whole `OverlayStyle` and reloads its texture on change, so selecting a family invalidates and re-renders it without extra preview code.

### 7. Presets preserve the font; resets clear it

Preset application copies the existing preset-controlled fields and leaves `font_family` untouched; preset matching ignores it so a custom font does not flip the indicator to Custom. `OverlayGroup::Text` reset and `reset_overlay_section` set it back to the default `None`.

Rationale: the font is a device and language-coverage choice, not a look preset. A user who needs a CJK-capable font should not lose it by trying the Cinema preset. An explicit Text or full reset still restores the default.

### 8. Run settings as a separate process

winit 0.30 permits exactly one event loop per process, and its Wayland backend cannot make a window invisible or unminimize it (`set_visible` is a no-op). Keeping one in-process settings window alive therefore cannot implement close-and-reopen on the target compositor.

The runtime instead spawns `current_exe() settings --client --config <runtime-config>` and tracks the child. The settings process sends `settings-changed`, capture, pause, resume, picker, and quit intents over the existing Unix control socket, and a background poller reads `status` every 500 ms to update paused/capture/status state. Closing the window terminates only that child. The runtime ignores an open request while the child is alive and reaps it on the next open. Runtime shutdown kills the child.

Alternatives considered:

- Keeping the event loop alive and hiding the window: rejected because winit Wayland cannot hide or restore it.
- Minimizing instead of closing: rejected because winit cannot unminimize on Wayland, so tray reopen would not restore it.
- Patching winit's global event-loop guard: rejected as unsupported and potentially unsafe platform state.
- One-settings-window-per-app IPC bridge: rejected as more machinery than the existing control socket needs.

A standalone `overglot settings` still forwards to a running instance, otherwise it opens a one-shot settings process with runtime controls disabled.

## Risks / Trade-offs

- **Wayland icon depends on installation** → A build-tree run without `overglot.desktop` still shows the compositor fallback, because Wayland has no direct window-icon path in winit. Mitigate by documenting that the icon association requires `packaging/install.sh`, adding `StartupWMClass`, and verifying an installed run on KDE Wayland.
- **Font list size and startup cost** → Cache the font database listing once and provide a filter field. The overlay's existing `FontSystem` is not rebuilt for listing because listing uses a separate short-lived database.
- **A saved font can vanish or lack glyphs** → Explicit family-existence check plus cosmic-text glyph fallback; the picker reports a fallback instead of showing blank text.
- **Binary asset duplication** → Keep the 256×256 PNG small, note the regeneration command in `packaging/README.md`, and never edit the PNG by hand.
- **Icon cache is user-local** → The installer now installs `index.theme`, forces the hicolor cache, and rebuilds KDE's service cache; a session that already cached a missing icon may still require a Plasma restart, which is documented.
- **Settings status is polled** → Pause/capture/status changes can lag by up to 500 ms in the settings window; actions themselves are sent immediately.
- **App id used by eframe storage** → eframe uses the root `app_id` for persistence only when persistence is enabled; this application does not enable it, so changing the id has no stored-state migration.

## Migration Plan

- Existing configs need no migration: a missing `font_family` loads as `None` and the overlay keeps today's system sans-serif rendering.
- Re-run `packaging/install.sh` to install the updated desktop entry and icon, install the hicolor index, and refresh desktop/icon caches; without reinstalling, Wayland icon association still points at the old entry.
- Settings windows already open from an older runtime are closed when the runtime restarts; no settings-window state is persisted across processes.
- Rollback is limited to reverting the app id and removing the optional config key; no persisted data changes shape.
