# Design

## Context

See `proposal.md` for motivation and the two spec deltas for required behavior. The current state that shapes the approach:

- `overglot-app` owns all interface rendering: `settings_ui/*` (about 4,300 lines), `tray.rs`, `models.rs`, `bergamot_ui.rs`, and the region-picker/positioner request helpers.
- `overglot-settings` owns the global TOML document and the merged `Config`. The document is serialized from typed structs and parsed through `RawConfig` with per-field defaults, so an absent `[ui]` table is naturally backward compatible.
- The runtime and the settings window are separate processes connected by a line-based Unix-socket control protocol. `ControlReply::Status(String)` currently carries the human-readable `TrayStatus::label()`; the settings window parses those English strings (`"Paused"`, `"Error..."`) to derive badges and errors.
- The on-screen region picker and overlay positioner draw instruction banners inside `overglot-overlay`, not in the egui settings process.
- Existing user-visible text is a mixture of Russian settings strings and English tray/status text. Raw configuration warnings and engine errors are English technical details shown in the UI.

## Goals / Non-Goals

**Goals:**

- One typed localization API usable from `overglot-app`, `overglot-settings` (only for the language value), and `overglot-overlay` (for picker/positioner banners).
- Compile-time and test-time completeness for Russian and English.
- Global persisted `[ui].language`, deterministic `system` resolution, immediate application in the settings window, and propagation to the tray without restart.
- Localize the whole user-visible chrome while keeping technical causes intact.

**Non-Goals:**

- Translating CLI help/output, tracing logs, raw engine/provider error text, configuration field identifiers, or diagnostic counters.
- Localizing the game subtitle content, the overlay's translated text, or the mock lines used to illustrate overlay previews.
- A translation-management UI, hot-reloading catalog files, or downloading language packs at runtime.
- Per-profile or per-window interface languages.

## Decisions

### D1: A dedicated `overglot-i18n` crate with a typed key catalog

Add `crates/overglot-i18n` with no UI dependencies and add it to the workspace dependencies. It exports:

- `UiLanguage { System, Russian, English }` — the persisted setting, with explicit serialized tokens `system`, `ru`, `en`.
- `Language { Russian, English }` — a resolved language guaranteed to have a catalog.
- `resolve(UiLanguage, env)` — resolves `System` from `LC_ALL`, `LC_MESSAGES`, `LANG`, otherwise Russian.
- `Key` — a generated enum of every interface string.
- `Key::text(Language) -> &'static str` and `Key::ALL` — lookup and iteration for completeness tests.

Use a local macro that declares each key once with its Russian and English text:

```rust
catalog! {
    // Navigation
    NavOverview => "Обзор", "Overview";
    NavProfiles => "Профили", "Profiles";
    // ...
}
```

The macro generates the enum, the exhaustive `match` for both languages, and the `ALL` slice. A missing translation is a compile error; `Key::ALL` lets tests assert every value is non-empty and that parameterized templates keep the same named placeholders in both languages. This is preferred over external TOML/JSON catalogs (runtime missing-file and missing-key risk, packaging work) and over a string-keyed map (no compile-time key checking). It avoids adding Fluent or another runtime localization dependency.

Call sites use `text(self.language, Key::NavOverview)`; parameterized messages use `format!(text(lang, Key::...), name = ...)` with named placeholders. Wording avoids grammatical plural machinery: counts are rendered as neutral labels such as `Step {done} of {total}` and `Warnings: {count}`.

Alternatives considered: a module inside `overglot-app` (cannot serve `overglot-overlay` without making the overlay depend on the app, which would invert dependencies); a `HashMap<&str, &str>` (misspelled keys become runtime failures); generated files from gettext (extra build tooling, no benefit for two complete catalogs).

### D2: Global `[ui]` section, additive and version-stable

Add to `overglot-settings`:

```toml
[ui]
language = "system" # system | ru | en
```

`Config` gains `pub ui: UiConfig` with `UiConfig { language: UiLanguage }` defaulting to `System`. `RawConfig` gains a defaulted `RawUi`; the loader parses the string, emits the existing warning format on an unknown value, and falls back to `System`. The section is machine-wide and is not added to `Profile`.

`CONFIG_VERSION` stays at `2`: the section is optional and additive, and requiring a version bump would force a rewrite without changing the interpretation of existing data. In `SettingsController::try_update`, the profile candidate continues to omit `ui`; `global_candidate` is built from the edited config and explicitly preserves only the profile-owned global defaults, so `ui.language` is written to the global file and survives profile switches.

Implementation notes:

- `UiLanguage` serializes with explicit tokens, not derived variant names, because `russian`/`english` are not the documented values.
- `Config::validate` needs no new range check: parsing and validation happen through the enum. Unknown raw values are handled by the loader warning path.
- The field will be present in `Config` after `merged()`, since profiles never override it.

### D3: The resolved language is passed explicitly, not stored globally

The runtime computes `Language` from the loaded config at startup and after `SettingsChanged`. The settings window derives its language from the draft config, so selecting a language updates the open window immediately; the debounced save then reaches the runtime, which updates the tray. `overglot-overlay` request types carry a resolved `Language`.

This avoids a process-global mutable current language, which would make tests order-dependent and would let two windows in one process disagree. It also keeps the system-locale read at explicit lifecycle points: startup and setting changes. A process environment change through `set_var` is not used as a live signal.

### D4: Stable status codes in the control protocol

Keep the wire shape `status:<payload>` but change the payload from a translated label to a stable code:

| Code | Meaning |
| --- | --- |
| `idle` | pipeline idle |
| `starting-capture` | capture is starting |
| `capturing` | capture is running |
| `translating` | translation in progress |
| `showing` | translation shown |
| `paused` | paused by the user |
| `error:<one-line detail>` | actionable error |
| `unknown:<raw>` | unrecognized input, displayed raw |

`TrayStatus` gets `code()`, `from_code()`, and `label(Language)`. The runtime publishes `self.status.code()` into `status_text`, so the control thread and settings status poller no longer care about language. The settings window parses codes for badges, error banners, and the paused flag; an unrecognized code shows the raw payload. Tray labels and tooltip are rendered from the language stored in `OverglotTray`; `TrayHandle::set_language` updates that field through `ksni` so the menu and tooltip are regenerated.

Error details remain exactly as produced by capture/OCR/translation: the code carries the raw one-line detail, and the localized label is a prefix, not a replacement.

### D5: Migrate strings by surface and keep technical detail raw

String migration order:

1. Shared settings chrome: navigation/page labels and subtitles, save states, toolbars, banners, shortcuts, theme helpers' caller strings.
2. Settings pages: Overview, Setup, Profiles, Translation, Capture, Advanced, and the Overlay inspector/preview chrome. Helper enums (`SettingsPage`, `OverlayPreset`, `OverlayGroup`, `OverlayPlacement` labels, position-source labels, `SetupItem`, `TranslationStyle`, engine-kind display names) gain `Language` parameters.
3. State labels: `ModelUi`, `BergamotUi`, package/engine status, and download/progress messages.
4. Tray actions, statuses, tooltip, and profile submenu labels.
5. On-screen region picker and positioner instruction banners. Add `language` to `PickerRequest`/`PositionRequest` through a `with_language` builder and pass the current resolved language at every production call site (runtime, standalone settings command, direct picker command, standalone positioner). Tests may keep the default Russian.
6. Standalone-app user-facing messages that are part of the settings experience, such as the settings status poller's disconnected text and the language/title of the settings window.

Raw values that must not be translated:

- `ConfigError` messages and configuration warnings: display a localized context (`Could not save settings`, `Invalid value`) followed by the raw message, preserving field identifiers.
- Provider/OCR/Bergamot/capture error strings embedded in status labels: localized prefix plus raw detail.
- Logs, diagnostics, and CLI output.

Target-language names are catalog entries: the picker renders `English`/`Russian` etc. in the UI language, while the stored code (`en`, `ru`, ...) is untouched. Custom codes remain displayed verbatim.

Window title: create the viewport with the localized title and send `ViewportCommand::Title` when the draft language changes. The eframe app id `overglot` remains unchanged.

### D6: Tests encode the contract

- `overglot-i18n`: locale priority and parsing (`LC_ALL` over `LC_MESSAGES` over `LANG`; `ru_RU.UTF-8`, `ru-RU`, `en_US.UTF-8`, `en-GB`, `C`, `POSIX`, unset), `UiLanguage` token round-trip, non-empty `Key::ALL`, and placeholder-set equality between languages.
- `overglot-settings`: default `[ui]` section, saving/loading `ru`/`en`/`system`, unknown value warning and fallback, profile updates preserving the global value, and no `ui` key in profile files.
- `overglot-app`: status code round-trip and unknown fallback; `TrayStatus` labels in both languages; settings page/helper labels present in both languages; paused parsing from the stable code; settings window title for both languages. Existing UI tests that assert Russian labels are updated to pass the language explicitly rather than relying on a global.
- `overglot-overlay`: picker/positioner request carries the chosen language and renders the matching banner (unit-level request/frame tests).

## Risks / Trade-offs

- **More than 500 literal sites across settings UI**: a mechanical migration can miss a literal or change layout. Mitigation: migrate by surface, make helpers take `Language` so the compiler finds call sites, keep a grep check for Cyrillic/English literal UI text in the touched modules, and review each page in both languages at the minimum window size.
- **English text is longer than Russian and can clip**: existing typography and wrapping rules remain. Mitigation: use wrapped labels/help text, verify at the minimum window size, and shorten catalog text rather than introducing horizontal scrolling.
- **Status protocol content changes**: a newer settings process talking to an older runtime would receive English labels and show them raw as an unknown status. The binary ships both sides together; `unknown:` handling makes the failure visible rather than blank. Mitigation: tolerate unknown codes and keep the raw text.
- **Config warnings and errors stay partly English**: this is intentional per scope, and the localized context makes clear that the raw part is technical detail. If users need fully localized validation text later, the field-keyed warning path can be extended independently.
- **Locale detection cannot cover every desktop convention**: `LANGUAGE`, `LC_ALL` with modifiers such as `ru_RU@euro`, or uppercase codes have edge cases. Mitigation: parse the language subtag case-insensitively and test the documented forms; unsupported forms fall back to Russian by design.
- **Rollback**: an older binary ignores the unknown `[ui]` table when loading, but may drop it when it next saves the global config, reverting the setting to `system`. Document that stopping the newer version, removing `[ui]`, and restarting is the clean rollback; no profile data is affected.
- **On-screen picker/positioner change surface**: these request types live in `overglot-overlay`; adding a language field touches app call sites and tests. Mitigation: use a builder with a safe default and update every production call site in the same task.

## Migration Plan

1. Add the i18n crate and catalog skeleton; add `UiLanguage`/`UiConfig` to config with tests before touching UI strings.
2. Wire the language through runtime, tray, and settings window, including stable status codes.
3. Migrate user-facing strings by surface, updating tests as each surface is converted.
4. Update README and `docs/settings.md`.
5. Verify `cargo check --workspace`, `cargo test --workspace`, `cargo fmt`, and a manual settings-window pass in both languages, including locale-based startup and live switching.

No stored-data migration is needed. Existing configurations load with `system`; the first save writes the `[ui]` section explicitly. Rolling back removes the section and leaves profiles, caches, and capture grants untouched.
