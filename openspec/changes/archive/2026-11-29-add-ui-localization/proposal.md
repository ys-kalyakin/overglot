# Proposal

## Why

The interface is hard-coded: the settings window mostly uses Russian strings, the tray and several dialogs use English, and some pages mix both. There is no way to choose the interface language, and every new label has to be edited in place. This makes the application hard to use for people who do not read Russian and makes future translations expensive and inconsistent.

## What Changes

- Introduce a localization system with a typed, compile-time catalog and two complete interface languages: Russian and English. Both catalogs must cover every user-facing string; a missing translation is a test failure, not a runtime fallback box.
- Localize the user-facing interface: the settings window (all pages, navigation, setup checklist, validation and status text), the tray menu and status, window title, progress and download feedback, and user-facing dialog/notification messages. Technical logs and raw diagnostic details remain unchanged.
- Add a global interface-language setting with `system`, `ru`, and `en` values. `system` is the default and resolves from the process locale (`LC_ALL`, `LC_MESSAGES`, then `LANG`), falling back to Russian when the locale is unsupported or unset. The stored value is `system`, not the resolved language, so changing the desktop locale later affects the next start.
- Add an **Interface language** selector to the settings window. The selector is global, not per game profile, and saves through the existing debounced auto-save flow. A change updates the open settings window immediately; the running tray picks it up through the existing settings-changed control path without a restart.
- Keep the interface language separate from the translation source and target languages. Changing the UI language SHALL NOT change translation behavior, profiles, or the translation cache.
- Extend the configuration with `[ui].language`; the section is additive, so no version bump or profile migration is required. A missing section loads as `system`, and an unknown value falls back to `system` with a configuration warning.
- Localize displayed status codes through stable internal status values rather than translating the control-protocol payload. The control channel keeps an untranslated status code; the tray and settings window render its localized label, with a raw detail appended for errors.
- Keep translation error details, OCR/provider diagnostics, and log messages in their existing technical form. Their localized context label may be translated, but the raw cause is preserved so bug reports stay actionable.
- Update the settings documentation and README to describe the language setting, the `system` behavior, and the supported languages.

Out of scope:

- Translating the command-line help, command output, logs, or technical diagnostics.
- Translating the overlay's translated subtitle text or adding new translation target languages.
- Per-profile interface languages or switching the interface language independently in each window.
- Languages other than Russian and English in this change; the catalog organization must allow adding a language later without touching call sites.
- Automatic online translation of the interface or downloadable language packs.

## Capabilities

### New Capabilities

- `ui-localization`: Interface-language selection and resolution (`system`/`ru`/`en`), complete typed catalogs, localized settings/tray/dialog presentation, safe fallback and missing-key behavior, and the boundary between localized UI text and untranslated technical diagnostics.

### Modified Capabilities

- `app-settings`: settings persistence gains the global `[ui].language` value; the settings navigation gains an Interface language control; tray controls and status labels become localized; language changes apply to the open settings window and running tray without a restart and do not affect profiles or translation settings.

## Impact

- **New code:** a localization module or crate with `UiLanguage`, locale resolution, and the Russian/English catalogs; settings and tray calls switch from literals to catalog lookups.
- **Affected code:** `crates/overglot-settings/src/config.rs` (new `[ui]` section, validation, warnings, serialization), `crates/overglot-settings/src/controller.rs` (global preservation and reload), `crates/overglot-app/src/settings_ui/*` and `crates/overglot-app/src/tray.rs` (all user-facing strings), `crates/overglot-app/src/runtime/*` (status rendering and settings reload).
- **Control protocol:** the status reply keeps a stable, untranslated status code (and optional error detail) so the settings process and tray can localize it without parsing translated text.
- **Configuration:** a backwards-compatible `[ui]` section; no profile format change, no cache change, no translation request change.
- **Dependencies:** no new runtime network or GUI dependency is required. If a catalog crate is added, it is a workspace crate with no external services.
- **Documentation:** README and `docs/settings.md` describe the selector, `system` detection, fallback to Russian, and the fact that logs and raw diagnostics stay in their technical form.
