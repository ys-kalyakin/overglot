# Design

## Context

See `proposal.md` for motivation and the four delta specs for behavior. The current implementation is a single `Config` document in `crates/overglot-settings/src/config.rs` version 1, loaded and saved atomically with mode `0600` by `SettingsController`. The settings window clones the whole document into `SettingsDraft` and writes it back. The runtime owns the controller, reloads it on `ControlCommand::SettingsChanged`, and `Pipeline::settings_changed` clears the translation cache when a context key component changes before resetting the dialogue session.

The relevant current behavior is:

- `Config` contains both global settings and game-specific values: `general`, `region`, `setup`, and `dialogue.advance_mode` are game-specific; `capture`, `ocr`, `pipeline`, `translation`, `overlay`, and the remaining `dialogue` values are global.
- The settings window is a separate process. It applies changes to the runtime through the line-based control socket in `overglot-settings/src/control.rs`.
- The tray is a `ksni` menu rebuilt from the current `OverglotTray` state. The CLI lives in `overglot-app/src/main.rs`.
- The ScreenCast portal chooses the captured monitor itself. `capture.output` is a calibration and picker hint, not a source selector, so a profile cannot switch the captured monitor.
- The archived OpenAI-compatible change is already part of the current specs: the provider section is `translation.openai`, streaming is supported, and the cache key includes the provider endpoint. This change must preserve that behavior.

## Goals / Non-Goals

**Goals:**

- Keep the runtime-facing `Config` shape and most settings UI code unchanged by merging global configuration with the active profile.
- Make profile switching an atomic runtime operation with a synchronous control reply.
- Preserve the existing translation cache across profile switches and context edits.
- Keep the portal capture path, overlay backend, OCR engine, and provider implementation untouched.
- Make migration from the current single file lossless and reversible.

**Non-Goals:**

- Global keyboard shortcuts, session transcript, automatic active-window detection.
- Per-profile overlay style, per-profile capture monitor, per-profile provider or credentials.
- Multi-language OCR, multiple subtitle regions, platform expansion.
- A profile-sharing or synchronization service.

## Decisions

### D1. Profile-owned fields

A profile owns exactly the game-specific values. Everything else stays in the global document.

| Setting | Owner |
|---|---|
| `general.source_language`, `general.target_language`, `general.game_notes` | profile |
| `region` | profile |
| `setup.region_confirmed`, `setup.languages_confirmed` | profile |
| `dialogue.advance_mode` | profile |
| `capture.*` (backend, fps, output, restore token) | global |
| `ocr.*` | global |
| `pipeline.*` | global |
| `dialogue.min_visible_ms`, `dialogue.max_pending_lines` | global |
| `overlay.*` | global |
| `translation.*` | global |
| `active_profile` | global |

`capture.output` deliberately stays global. The portal selects the captured monitor, and a profile that claims to switch monitors would be misleading.

Alternatives considered:

- **Full configuration snapshot per profile.** Rejected: it duplicates provider, credentials, OCR models, and timing; changing one global value would require touching every profile.
- **A `[profiles]` table inside one file.** Rejected: a corrupt profile would put the global configuration at risk, and profiles could not be shared or inspected independently.
- **Per-profile overlay appearance and capture monitor.** Deferred: appearance is mostly driven by the region and global taste; monitor switching is not supported by the portal.

### D2. Storage layout and identity

```text
$XDG_CONFIG_HOME/overglot/config.toml          # global, version 2
$XDG_CONFIG_HOME/overglot/profiles/default.toml
$XDG_CONFIG_HOME/overglot/profiles/elden-ring.toml
```

The global file contains `version = 2`, `active_profile`, the global sections, and the profile-owned fields as defaults for newly created profiles. The active profile overrides `general`, `region`, `setup`, and `dialogue.advance_mode` at runtime; those values live authoritatively in the profile file.

A profile file is a small complete document for its owned fields:

```toml
version = 1
name = "Elden Ring"

[general]
source_language = "ja"
target_language = "ru"
game_notes = "Glossary: ..."

[region]
x = 0.15
y = 0.78
w = 0.70
h = 0.16

[dialogue]
advance_mode = "manual"

[setup]
region_confirmed = true
languages_confirmed = true
```

The **slug** is the file stem. It is the stable identity used by `active_profile` and the control protocol. The slug is generated from the display name: Unicode is folded to lowercase ASCII `[a-z0-9-]`, runs of other characters become `-`, leading/trailing `-` are removed, an empty result becomes `profile`, and a numeric suffix resolves collisions. `default` is reserved. The display name is trimmed, non-empty, at most 64 characters, free of control characters and line breaks, and unique case-insensitively.

Renaming changes only the `name` field, not the file stem. External launch options that use the display name must be updated after a rename; options that use the slug survive. `overglot profiles` prints both.

Alternatives considered:

- **Use the display name as the identity.** Rejected: closures over paths, spaces, Unicode, and case collisions make file and control-protocol handling fragile.
- **Use UUIDs.** Rejected: unnecessary indirection for a user-editable configuration format; slugs are readable and shareable.

### D3. Load, merge, and split

The existing `Config` remains the document type for the global file and for the merged runtime view; a new `Profile` type owns the game-specific subset. `SettingsController` holds all three:

- `global: Config`: version 2 document with global sections, `active_profile`, and the profile-owned defaults.
- `profile: Profile`: version 1 document with the profile-owned fields and `name`.
- `config: Config`: the merged runtime view consumed by the runtime, settings UI, setup facts, and pipeline.

`SettingsController` is the single merge point:

```text
Config (global) + Profile -> Config (merged)
Config (edited by UI)     -> Config (global defaults preserved) + Profile
```

The merge copies the global sections and replaces the profile-owned sections. The split is by fixed ownership, not by a dirty mask:

- `Profile` is built from `draft.general`, `draft.region`, `draft.setup`, and `draft.dialogue.advance_mode`.
- The global candidate keeps the edited global fields and restores `general`, `region`, `setup`, and `dialogue.advance_mode` from the previous global document. This keeps the global defaults stable when the user edits the active profile.
- `active_profile` changes only through `select_profile`, never through a generic edit.

This lets most settings code keep editing a single `Config` value. `SettingsDraft` continues to hold the merged draft; `save` delegates to `controller.update(|config| *config = draft.clone())`, and `update` performs the split. The existing calls in `set_region`, `confirm_languages`, `set_restore_token`, and `set_api_key` keep working because the field they edit determines the target document.

Validation runs on the merged candidate before writing. Each document is also validated by merging it with a default counterpart, so a value that is currently masked by the other document cannot become invalid when a new profile inherits it.

The settings draft records the slug it was loaded for. If the active profile changes externally, `save` refuses and reports that a reload is required; the window can then reload or warn about unsaved edits. This prevents an old draft from overwriting a newly selected profile.

Alternatives considered:

- **Separate drafts for global and profile.** Rejected: it would touch every settings page and duplicate the existing `Config` view.
- **Compare the draft with the base to infer changed fields.** Rejected: the split is deterministic by field ownership; change tracking is unnecessary.

### D4. Persistence and migration

The global `Config` and each `Profile` are written with the same atomic helper: a `0600` temporary file in the destination directory, `sync_all`, and `rename`. The profiles directory is created with mode `0700`. Profile names are validated before joining them to the directory; the slug must contain only the allowed characters, so a user-supplied name cannot escape `profiles/`.

Version handling:

- The global loader accepts `version = 1` and `version = 2`.
- On version 1, the existing document becomes the global `Config`; its `general`, `region`, `setup`, and `dialogue.advance_mode` also become `profiles/default.toml` with `name = "Default"`. The global document keeps those values as new-profile defaults.
- Before writing the migrated documents, the original file is copied to `config.toml.v1.bak` (best effort, mode `0600`).
- The profile file is written first, then the global file with `active_profile = "default"`. If the global write fails, the v1 file remains and the next start retries; the profile file is idempotent.
- Unknown versions still fall back to defaults with a warning and preserve the file, as today.
- A missing `profiles/default.toml` is synthesized from defaults on load and written on the next save. A missing or corrupt active profile falls back to `default` and reports a warning; it is never overwritten automatically.

Rollback: stop the application, restore `config.toml.v1.bak` over `config.toml`, and remove or ignore `profiles/`. The v1 loader ignores the directory. This is documented in the migration notes.

### D5. Runtime switch and synchronous control

`ControlCommand` gains `Profile(String)`. Because it no longer has a fixed `&'static str` form, the enum loses `Copy`, and the client uses an `encode()` method: static commands keep their current text, `Profile` writes `profile <name>`. The parser treats a line starting with `profile ` as the payload and rejects empty names, control characters, and names longer than 128 bytes; the line limit remains 4096.

The current control thread replies `Ok` as soon as a command is queued. Profile activation needs the result of the apply, so the control thread wraps `Profile` in a request with a one-shot reply channel:

```text
ControlClient --profile name--> control thread
                              |
                              +--> RuntimeCommand::ControlSync(Profile(name), reply)
                                            |
                                            v
                                    controller.select_profile
                                    reload + on_settings_changed
                                            |
                                            v
                                    ControlReply::Ok | Error
```

The runtime applies the profile before the wrapper execs the game. Other commands keep their fire-and-forget reply. The control client's existing 2 s timeout bounds the wait.

`SettingsController::select_profile(name)` resolves the name or slug, validates the profile, writes the new `active_profile` to the global document, and reloads the merged config. A write or validation failure leaves the previous active profile in place.

The runtime then follows the existing `on_settings_changed` path:

- `controller.reload()` reads the new global and profile.
- `ocr_changed` reloads the OCR engine if the source-language mode changed.
- `translation_changed` and `capture_changed` stay false because provider/model/key/context and fps/backend are global.
- `PipelineEvent::SettingsChanged` resets the dialogue session through the existing `region_changed` path: generation bump, cancel in-flight work, clear the line table, display queue, and conversational context, hide the overlay.
- The overlay is destroyed and recalibrated against the new region.
- `ensure_ready` keeps the pipeline idle when the new profile's setup is incomplete.
- The tray profile list and active name are refreshed.

The cache clear in `Pipeline::settings_changed` is removed. The pipeline's cache already keys entries by provider endpoint, model, target language, game notes, prompt fingerprint, and context options; profile-specific values are part of the key, so entries coexist. Old entries become unreachable when the context changes, but switching back can reuse them. The journal's existing bounds and LRU pruning cap growth. The conversational context is still cleared on a switch because it belongs to the previous session.

The wrapper's policy: if the profile command returns `Error`, it prints the available profiles and exits non-zero without exec. If the instance is not running, the wrapper starts the application in a new session (`setsid`) so Steam's process-group cleanup cannot kill it, waits for the control socket with a bounded retry, applies the profile, sends `Resume` and `Capture`, and then `exec`s the game. If the application cannot start, it prints a warning and still execs the game. The game command is passed through unchanged; the wrapper never supervises it.

### D6. Settings UI

Add `SettingsPage::Profiles` between Overview and Overlay. The page lists profiles with their active marker and setup status and offers create, duplicate, rename, delete, and select. `default` cannot be deleted; deletion requires confirmation; deleting the active profile selects `default`. The page shows the stable slug so users can use it in launch options.

The active profile is also shown as a chip in the settings header and on Overview. The Translation page marks languages and game information as per-profile; the Capture page marks the region as per-profile; the Overlay behavior section marks advance mode as per-profile. Global sections keep their current presentation.

Profile actions save the current draft first when it is dirty. Selecting a profile then updates the controller's active profile and reloads the draft. If the draft is invalid, the switch is blocked with the existing inline error path. The window checks the active slug on a short timer (the UI already repaints and polls model/picker state) so a tray or wrapper switch is reflected; a dirty draft produces a warning instead of a silent overwrite.

The Setup page reads the merged config, so region and language items reflect the active profile while capture permission, credential, and models remain global. The region picker continues to save through `SettingsController::set_region`, which now targets the profile. The runtime picker path is unchanged except that the controller writes the profile.

### D7. Tray and CLI

The tray holds a profile list `{ slug, name, active }` and an active profile name. The menu gains a `Profiles` submenu; the active entry is marked in its label. Selecting an entry sends `TrayAction::SelectProfile(slug)` to the runtime, which calls the same apply path as the control command. The title/tooltip includes the active profile, for example `overglot — Elden Ring — Translating`.

The CLI adds:

- `overglot profiles`: load the controller from disk and print `Name (slug)` with the active entry marked. It does not require a running instance.
- `overglot profile <name>`: send `ControlCommand::Profile`; require a running instance; print the reply and exit non-zero on error.
- `overglot launch --profile <name> -- <command...>`: the wrapper described in D5.

The profile command is the only control command that waits for the runtime's reply. The other CLI commands keep their current behavior.

### D8. Security and privacy

Profile files contain game notes, region, language choices, and setup flags; they contain no credentials or capture tokens. They are still owner-only (`0700` directory, `0600` files) because game notes are user content. Slugs are validated before use, writes go through a temporary file and `rename`, and profile names are rejected if they contain path separators, control characters, or line breaks. The wrapper logs only the profile name, never credentials.

### D9. Testing

- Unit: profile parse/serialize/validate, slug generation and collisions, merge/split, v1 migration, backup behavior, corrupt and missing profiles, owner-only permissions.
- Control: `profile <name>` encode/parse, including spaces and rejection of invalid names; synchronous reply success and failure.
- Runtime: profile switch cancels in-flight work and hides the overlay; a late result is not displayed or cached; the cache survives a switch; OCR reloads only when the source language changes; capture continues; incomplete setup idles the pipeline.
- Settings UI: profile list, create/duplicate/rename/delete, save-before-switch, invalid draft blocks a switch, external switch detection.
- Tray: submenu labels, active marker, selection action.
- CLI/wrapper: listing, selection with and without an instance, unknown profile, startup failure, `exec` passthrough, detached start (integration test with a temporary script and a temporary control socket).
- Manual KDE: switch between two profiles while a game is running; verify region/overlay placement, language/notes, setup, and that switching back reuses cached lines. Verify the portal monitor limitation is documented and that changing the game's monitor still requires a new grant.

## Risks / Trade-offs

- **[Two files, no cross-file atomicity]** → Validate both documents first, write the profile first and the global second, reload from disk after any failure, and report the error. A failed global write leaves the new profile file valid but inactive; the next selection retries. Keep the v1 backup for migration rollback.
- **[A profile switch mid-line resets the panel]** → Expected: a new game session starts with a clean panel. Cached translations remain available for repeated lines. The wrapper applies the profile before the game starts, so the reset is normally invisible.
- **[The portal can capture only one monitor at a time]** → Profiles intentionally exclude `capture.output`; changing the game monitor requires a new portal grant and possibly a new region. Document this in the usage and capture guides instead of promising per-profile monitor switching.
- **[Cache grows across many games]** → The persistent journal is already bounded to 20,000 entries / 32 MiB with LRU pruning; the hot layer is 1,024 entries. The change does not alter those bounds. If eviction becomes noticeable, the bounds can be revisited separately.
- **[Profile names with spaces/Unicode in the line protocol]** → The parser takes the rest of the line after `profile `, rejects control characters and newlines, and caps the length; the control socket already caps the line at 4,096 bytes.
- **[Draft overwrite after an external switch]** → `SettingsDraft` records its slug and refuses to save when the controller's active slug differs; the UI offers a reload and warns about unsaved edits.
- **[Wrapper start race or stale socket]** → Try the control socket first; if the app cannot bind because another instance won the race, retry the control command; if the app never becomes reachable, warn and still launch the game.
- **[Renaming a profile breaks launch options that use the display name]** → The slug is stable; `overglot profiles` shows both, and the docs recommend slug-based launch options when renames are expected.
- **[A corrupt active profile at startup]** → Fall back to `default`, report the path and parse error, and leave the file untouched for inspection.
- **[Per-profile overlay style is not available]** → Document the limitation; users can change the global appearance. If needed, add it later as another override field.
- **[Hotkeys and transcript are not included]** → Separate changes; this one deliberately keeps the scope to profiles, switching, and the launch wrapper.

## Migration Plan

1. Add version-2 handling, `active_profile`, `Profile`, slug/name handling, and the atomic document writer.
2. Add the profile registry and merge/split logic to `SettingsController`; keep the merged `Config` API.
3. On first load of a version-1 file, create `profiles/default.toml`, back up the original, and write the version-2 global file. If any step fails, leave the v1 file in place and retry next start.
4. Add the synchronous `Profile` control command and the runtime apply path; remove the cache clear from `Pipeline::settings_changed`.
5. Add the Profiles page, active-profile chip, setup changes, tray submenu, and CLI commands.
6. Add the launch wrapper with detached start, bounded socket wait, profile application, and `exec`.
7. Update `README.md`, `docs/usage.md`, `docs/settings.md`, `docs/translation.md`, `docs/capture.md`, and `packaging/README.md` for the profile layout, migration, launch options, and cache policy.
8. Rollback: restore `config.toml.v1.bak`, remove or ignore `profiles/`, and restart with the previous release. The v1 loader ignores the profiles directory.

## Open Questions

- Should the Profiles page list corrupt profile files with a delete action, or only report them in warnings? Deferrable; the spec requires reporting, not a repair UI.
- Should the active profile be shown in the overlay for a moment after a switch? Deferrable; the tray and settings already show it.
- Should `overglot profiles` read from the running instance rather than disk? The runtime persists selections to the global file, so disk is authoritative; no instance dependency is a feature.
