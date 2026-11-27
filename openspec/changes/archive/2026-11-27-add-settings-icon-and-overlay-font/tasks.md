# Tasks

## 1. Window identity and icon

- [x] 1.1 Generate `crates/overglot-app/assets/overglot.png` (256×256, transparent background) from `packaging/icons/hicolor/scalable/apps/overglot.svg`, and verify with `identify` that the PNG has the expected dimensions and alpha channel.
- [x] 1.2 Add a `settings_viewport()` helper in `crates/overglot-app/src/settings_ui/mod.rs` that sets `app_id` to `overglot`, embeds and decodes the PNG as the window icon, and keeps the existing title and size settings; verify a unit test asserts the app id and that the icon is present.
- [x] 1.3 Add `StartupWMClass=overglot` to `packaging/overglot.desktop`; install the hicolor `index.theme`, force the icon cache, and rebuild KDE's service cache in `packaging/install.sh`; document the PNG regeneration and reinstall requirement in `packaging/README.md`; verify with `desktop-file-validate` and `kiconfinder6 overglot`.
- [x] 1.4 Confirm both settings entry points share the same identity: verify the unit test from 1.2 covers the viewport builder used by `run_settings`, and check `open_settings_command` still calls `run_settings` without a separate viewport configuration.

## 2. Font family configuration

- [x] 2.1 Add `font_family: Option<String>` to `OverlayStyle` in `crates/overglot-core/src/overlay.rs` with `None` as default, skip serialization when unset, and validate against empty values, control characters, and the 128-character limit; verify with core unit tests for a valid name, `None`, an empty explicit value, a control character, and an over-long name.
- [x] 2.2 Extend `RawOverlay` and the `Config::parse_str` overlay path in `crates/overglot-settings/src/config.rs` to trim the key, treat blank values as unset, warn on invalid values, and fall back to `None`; verify config tests cover round-trip persistence, a missing key defaulting to `None`, an invalid value producing an `overlay.font_family` warning, and a TOML save omitting the key when unset.
- [x] 2.3 Add `font_family` to the documented `[overlay]` sample in `README.md` as a commented example and mention the field in `docs/settings.md`; verify the documented sample still parses cleanly in `the_documented_config_parses_without_warnings`.

## 3. Font enumeration and overlay rendering

- [x] 3.1 Add a cached `font_families()` listing in `crates/overglot-overlay/src/layout.rs` using `cosmic_text::fontdb`, with a pure deduplication/sorting helper; verify unit tests cover case-insensitive deduplication, sorted output, and a non-empty result when system fonts are available.
- [x] 3.2 Replace the hard-coded `Family::SansSerif` in `TextRenderer::shape`/`shape_fitted` with the family resolved from `OverlayStyle`, checking that the requested family exists in `fontdb` before using `Family::Name`; verify overlay layout tests render text with an installed family and render readable pixels for an uninstalled family through fallback.
- [x] 3.3 Preserve the selected family through scaled overlay styles and the picker banner, and add assertions to the existing `scaled_style` test; verify `cargo test -p overglot-overlay` passes.

## 4. Settings UI and preview

- [x] 4.1 Add a cached installed-family list and a filter string to `SettingsApp`, then add a searchable font family picker to the Text card in `crates/overglot-app/src/settings_ui/overlay.rs` with a System default option, installed families, and a fallback warning when the saved family is missing; verify a pure filter helper with unit tests and check the page manually at wide and narrow widths.
- [x] 4.2 Apply the font family behavior to presets and resets in `crates/overglot-app/src/settings_ui/presets.rs`: presets preserve the family, preset matching ignores it, the Text group reset clears it, and the full Overlay reset clears it; verify each behavior with unit tests.
- [x] 4.3 Confirm the preview re-renders on a family change through the existing full-style comparison and add a preview test that renders with a selected installed family and produces non-empty pixels; verify `cargo test -p overglot-app` passes.
- [x] 4.4 Document the font picker, System default, missing-font fallback, and preset/reset behavior on the Overlay page in `docs/settings.md`; verify the text names the visible controls and matches the implemented labels.

## 5. Settings process lifecycle

- [x] 5.1 Add a `settings-changed` control command, map settings intents to control commands, and verify the control round-trip tests and the UI-to-control mapping test.
- [x] 5.2 Replace the in-process settings thread with a `settings --client --config <path>` child process tracked by the runtime, and verify closing the window leaves the runtime and tray alive.
- [x] 5.3 Add the settings status poller for paused/capture/runtime status and verify pause/resume/capture actions reach the runtime.
- [x] 5.4 Verify on KDE Wayland that closing a runtime-opened settings window and opening it again creates a fresh window without `EventLoop can't be recreated`.
- [x] 5.5 Document that runtime settings run as a separate process, closing them does not stop the tray app, and reopening works repeatedly; verify the text matches `docs/settings.md`.

## 6. Integration verification

- [x] 6.1 Run `cargo fmt --check`, `cargo test --workspace`, and `openspec validate add-settings-icon-and-overlay-font --strict`; verify all commands succeed.
- [x] 6.2 Build and install with `cargo build --release && packaging/install.sh`, refresh the desktop cache if needed (`kbuildsycoca6`), then open settings from the tray and from `overglot settings` on KDE Wayland and verify the titlebar/task switcher shows the Overglot icon instead of the fallback Wayland icon.
- [ ] 6.3 With the installed build, enable the preview's history and pending states, switch between System default and an installed family, and verify the preview, the live overlay, and the persisted value after restart all use the selected family.
- [ ] 6.4 Set `overlay.font_family` in the config to a family that is not installed, reopen settings, and verify the picker reports the fallback while the preview and live overlay still render readable text with system fallback fonts.
- [x] 6.5 Close and reopen settings from the tray twice without restarting the runtime, and verify each window opens and the runtime keeps capturing/translating.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived specs and the final config sample after archive.
