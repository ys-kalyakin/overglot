# Tasks

## 1. Localization Foundation

- [x] 1.1 Create `crates/overglot-i18n` with `Cargo.toml` and `src/lib.rs`, add it to the workspace members and `[workspace.dependencies]`, and verify `cargo check -p overglot-i18n` succeeds.
- [x] 1.2 Implement `UiLanguage`, `Language`, explicit serde tokens (`system`, `ru`, `en`), and locale resolution over `LC_ALL`, `LC_MESSAGES`, `LANG` with an injectable environment source. Add unit tests for priority, `ru_RU.UTF-8`, `ru-RU`, `en_US.UTF-8`, `en-GB`, `C`, `POSIX`, unset, and unsupported locales; verify `cargo test -p overglot-i18n`.
- [x] 1.3 Implement the catalog macro, `Key`, `Key::text`, and `Key::ALL`, then add shared navigation, action, status, and settings-chrome keys for both languages. Add tests that every key is non-empty in both languages and that parameterized templates have identical named placeholders; verify `cargo test -p overglot-i18n`.

## 2. Configuration and Persistence

- [x] 2.1 Add `overglot-i18n` to `overglot-settings` dependencies, then add `UiConfig` with the global `[ui].language` field to `Config`, `RawConfig`, and serialization, defaulting to `system`. Parse unknown values through the existing warning-and-default path. Add config tests for a missing section, each valid value, round-trip serialization, and an invalid value that warns and falls back to `system`. Verify `cargo test -p overglot-settings config`.
- [x] 2.2 Update `SettingsController::try_update` and profile save paths so the UI language is written only to the global document and profile files never receive a `ui` key. Add controller tests for save, reload, profile switch, and no change to profile files. Verify `cargo test -p overglot-settings controller`.
- [x] 2.3 Document the `[ui]` section, its default, the accepted values, and the no-version-bump compatibility rule in `docs/settings.md` and the README config section. Verify the documented TOML matches the serializer output by loading an example through the config tests or a temporary config fixture.

## 3. Status Codes and Tray

- [x] 3.1 Add `overglot-i18n` to `overglot-app` dependencies, then implement stable `TrayStatus` codes (`idle`, `starting-capture`, `capturing`, `translating`, `showing`, `paused`, `error:<detail>`, `unknown:<raw>`), `from_code`, `code`, and `label(Language)`, plus localized action labels, tooltip, status, and profile submenu. Add unit tests for code round-trips, unknown fallback, both-language labels, and pause/resume menu labels. Verify `cargo test -p overglot-app tray`.
- [x] 3.2 Resolve the language in `Runtime` at startup and after `SettingsChanged`, add `TrayHandle::set_language`, publish stable status codes through `status_text`, and refresh the tray when the language changes. Add or update runtime tests for initial resolution, settings reload, and an unchanged status code across a language switch. Verify `cargo test -p overglot-app runtime`.
- [x] 3.3 Update the settings status poller and status rendering to parse stable codes, derive the paused state from `paused`, show localized error context with the raw detail, and render unknown codes verbatim. Add tests for paused/error/unknown parsing and both-language badges. Verify `cargo test -p overglot-app settings_ui`.

## 4. Settings Window Localization

- [x] 4.1 Add a resolved `language` field to `SettingsApp` derived from the draft config, localize the viewport/window title, and add the Overview interface-language selector wired to `[ui].language` through the normal auto-save flow. Update the title on a language change without reopening the window. Add tests for selector values, immediate language state, and both titles. Verify `cargo test -p overglot-app settings_ui`.
- [x] 4.2 Localize navigation labels and page subtitles, toolbar actions, save states, global banners, inline error context, and the Setup checklist. Update the setup/save-state tests to pass a language explicitly. Verify `cargo test -p overglot-app settings_ui` and a grep audit that the migrated modules contain no Russian UI literals outside raw technical detail.
- [x] 4.3 Localize the Overview and Profiles pages, including quick actions, profile notices, create/duplicate/rename/delete confirmations, and per-profile indications. Add or update tests for setup progress text and profile action labels in both languages. Verify `cargo test -p overglot-app settings_ui`.
- [x] 4.4 Localize the Overlay page and inspector, overlay presets and their descriptions, placement and position-source labels, history/pending controls, reset actions, and preview chrome. Pass `Language` into the affected helper functions. Update preset/position tests to check Russian and English labels. Verify `cargo test -p overglot-app settings_ui`.
- [x] 4.5 Localize the Translation page: source/target labels and language names, style labels/descriptions, the engine chain, per-engine panels, credential states, and Bergamot model/engine labels and progress messages. Keep stored language codes and provider identifiers unchanged. Update style/target-language tests for both languages. Verify `cargo test -p overglot-app`.
- [x] 4.6 Localize the Capture and Advanced pages, OCR model states and progress, capture-permission states, filter-pattern help, timing/concurrency controls, and diagnostics labels. Keep raw model/provider error details unchanged. Update model/capture tests for both languages. Verify `cargo test -p overglot-app`.

## 5. On-Screen Picker and Positioner

- [x] 5.1 Add `overglot-i18n` to `overglot-overlay` dependencies, then add a resolved language to `PickerRequest` and `PositionRequest` through a `with_language` builder, localize the picker and positioner instruction banners, and keep the mock panel content unchanged. Add overlay tests that each banner renders in Russian and English. Verify `cargo test -p overglot-overlay`.
- [x] 5.2 Pass the current resolved language at every production picker/positioner call site: runtime, standalone settings window, standalone `pick-region` command, and standalone positioning flow. Add app tests for request construction with a non-default language. Verify `cargo test -p overglot-app`.

## 6. Documentation

- [x] 6.1 Update `README.md` with the global interface-language setting, supported languages, the `system` locale-detection order and Russian fallback, and the boundary that logs and raw diagnostics stay technical. Verify every command and path mentioned matches the implementation.
- [x] 6.2 Update `docs/settings.md` with the selector location on Overview, immediate-apply behavior, global scope, profile independence, configuration example, and the rollback note. Verify the page descriptions match the final navigation and controls.

## 7. Integration Verification

- [x] 7.1 Run `cargo fmt --check`, `cargo check --workspace`, and `cargo test --workspace`; fix all failures and confirm the commands exit successfully.
- [x] 7.2 Audit user-facing string literals in `settings_ui/`, `tray.rs`, `models.rs`, `bergamot_ui.rs`, `region_picker.rs`, `overlay_positioner.rs`, `main.rs`, and the overlay picker/positioner. Confirm every remaining literal is mock content, a raw technical detail, a config field identifier, or a log/CLI string; record the allowed exceptions in the audit.
- [x] 7.3 Manually open the settings window and tray in both languages, including a `system` start with `LANG=en_US.UTF-8` and `LANG=ru_RU.UTF-8`, and exercise one picker and one positioner banner. If no graphical session is available, record that limitation and rely on the catalog, config, status, title, and request tests.

## Verification notes

- The literal audit leaves only brand names and technical identifiers (`Overglot`, engine names, `portal`, `layer-shell`, API-key placeholders, URLs), preview/positioner mock subtitle content, logs and CLI output, raw provider/engine diagnostics, and test data in the audited modules.
- Settings, system-locale startup, and the picker/positioner banners were checked visually in English and Russian from the debug build. The tray was not restarted because an older release instance owns the shared tray/control socket; tray labels and live language propagation are covered by the tray and runtime unit tests.

## Workflow follow-up

- Archive the change after review and a clean workspace verification.
