# Proposal

## Why

The settings window shows the generic Wayland icon instead of Overglot's own icon because the window's Wayland `app_id` defaults to its title (`Overglot settings`) and does not match the installed `overglot.desktop` entry. Separately, the overlay always renders with the hard-coded `sans-serif` family, so users cannot match a game's typography or choose a font that covers their language's glyphs well.

## What Changes

- Give the settings window the stable desktop identity `overglot` so Wayland compositors can associate it with `overglot.desktop` and show the Overglot icon instead of the fallback Wayland icon.
- Embed the existing Overglot icon in the application and set it as the native window icon for platforms that support window icons (notably X11); keep the installed desktop entry and icon assets as the icon source for Wayland.
- Add `StartupWMClass` to the desktop entry so X11 window grouping and icon lookup also resolve to Overglot.
- Run the settings window as a separate process controlled through the existing Unix control socket, so closing it never stops capture, translation, the overlay, or the tray and opening it again works without restarting the application.
- Refresh the user-local hicolor theme index and caches during installation so KDE can resolve the newly installed `overglot` icon without a session restart.
- Add a persisted `overlay.font_family` setting. Unset means the system sans-serif default. The Overlay page SHALL present a picker of installed font families plus a "System" option, and the live preview and the running overlay SHALL use the selected family immediately.
- Keep glyph fallback intact: when the selected family lacks a glyph or is unavailable, the renderer SHALL fall back to system fonts instead of dropping text. The preview SHALL show the same fallback result as the live overlay.
- Presets SHALL preserve the user's chosen font family; the Text group reset and the full Overlay reset SHALL restore the system default.
- Update the settings documentation and sample configuration.

Out of scope:

- Font weight, style, letter spacing, or per-slot font selection.
- Importing or bundling custom font files; the picker lists fonts already installed on the system.
- Changing the tray icon or the egui settings-window UI font.
- Writing desktop entries at runtime; desktop integration continues to come from `packaging/install.sh`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-integration`: add the application's desktop identity and icon association, including the Wayland `app_id`/desktop-entry match and the native window icon fallback.
- `subtitle-overlay`: add the persisted font family to the overlay appearance settings and define rendering and glyph-fallback behavior for the selected family.
- `app-settings`: add the Overlay-page font family picker, its system-default option, and immediate preview/apply behavior.

## Impact

- **Desktop identity:** `run_settings` viewport configuration in `crates/overglot-app/src/settings_ui/mod.rs`, a new embedded PNG icon asset, `packaging/overglot.desktop`, and `packaging/install.sh` icon-cache refresh.
- **Settings lifecycle:** the runtime spawns `overglot settings --client` instead of running the window on an internal thread; the settings process sends `SettingsChanged`, pause, resume, capture, and picker intents over the control socket and polls runtime status.
- **Control protocol:** a `settings-changed` command and a settings status poller in the settings client.
- **Configuration:** `OverlayStyle` in `crates/overglot-core/src/overlay.rs`, the `[overlay]` parsing and validation path in `crates/overglot-settings/src/config.rs`, and the sample config in `README.md`.
- **Rendering:** `TextRenderer` shaping in `crates/overglot-overlay/src/layout.rs` and a reusable installed-font-family listing.
- **Settings UI:** Text card in `crates/overglot-app/src/settings_ui/overlay.rs`, presets/resets in `presets.rs`, and preview invalidation in `preview.rs`.
- **Tests:** config round-trip/validation tests, preset preservation/reset tests, viewport identity/icon tests, and overlay render tests for a selected family and fallback.
- **No new Rust dependencies:** `eframe` already provides PNG icon decoding; `cosmic-text` already re-exports `fontdb` for family enumeration.
