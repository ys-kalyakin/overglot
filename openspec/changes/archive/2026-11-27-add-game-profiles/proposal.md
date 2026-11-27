# Proposal

## Why

Overglot is feature-complete for a single game, but its configuration is one global set: the subtitle region, languages, game information, and advance mode are all game-specific, yet every new game requires manual reconfiguration and the first-run setup state is tied to the application rather than to the game. For anyone with more than one game in their library, this is the main usability barrier left after the MVP.

## What Changes

- Introduce named game profiles with a bounded set of per-game overrides: subtitle region, source-language mode, target language, game information/glossary, and dialogue advance mode.
- Keep the provider, model, credential, OCR models and tuning, capture backend and output, pipeline timing, overlay appearance, and other technical settings global. Profiles are overrides, not full configuration snapshots.
- Add profile management to the settings UI: create, duplicate, rename, delete, and select a profile, with the active profile always visible and validated. An invalid or unreadable profile SHALL be reported and SHALL NOT prevent startup or replace the previously active profile; the default profile SHALL NOT be deletable, and deleting the active profile SHALL fall back to the default.
- Persist profiles as owner-only files under the XDG config directory and keep the active profile in the global configuration. Migrate an existing `config.toml` into a `default` profile without data loss.
- Move first-run confirmation of the region and language pair into the profile, while keeping the credential and OCR-model steps global. A new profile starts with its own unconfirmed region and languages; duplicating a profile copies the confirmations.
- Apply a profile switch atomically through the existing control channel without restarting the application: apply the overrides, reset the dialogue session, cancel work that belongs to the previous session, hide the overlay, and start fresh. The translation cache SHALL be preserved.
- Add a launch wrapper for launchers that can run a command, such as Steam: `overglot launch --profile <name> -- <command...>`. It activates the profile, ensures capture is running, and then execs the game. If no instance is running it starts one detached; an unknown profile fails before the game is launched, while an Overglot startup failure warns and still launches the game.
- Add tray and CLI entry points for profile selection and listing, and show the active profile in the tray/status.
- Change the translation-cache invalidation policy: context changes are already separated by the cache key, so switching profiles or changing languages/game information SHALL NOT wipe both cache tiers; stale entries age out through the existing bounds.
- Document the profile model, migration, launch-wrapper setup, and cache behavior.
- **BREAKING** (configuration surface): the single `config.toml` becomes a global configuration plus per-profile files. Existing files are read and migrated, so the break is limited to the file layout, not to user data.

Out of scope for this change:

- Global keyboard shortcuts and the session transcript (separate changes).
- Automatic active-window or game detection. The launch wrapper is the only automatic profile-selection mechanism in this change.
- Per-profile overlay appearance and per-profile capture-monitor selection. Overlay appearance and the capture source remain global; the portal chooses the captured monitor.
- New OCR languages, multiple subtitle regions, and platform expansion.

## Capabilities

### New Capabilities

- `game-profiles`: Named per-game configuration overrides, profile lifecycle, active-profile selection and persistence, migration of existing configuration, per-profile setup state, atomic runtime switching, and launch-time activation through the wrapper.

### Modified Capabilities

- `app-settings`: Adds profile management and selection to settings, makes region and language setup per-profile while credentials and models stay global, adds tray/CLI profile entry points, and defines profile persistence and migration. Language and context edits become per-profile and no longer require clearing the translation cache.
- `auto-translation-pipeline`: Defines the runtime behavior of a profile switch: the active dialogue session resets and pending work is cancelled, while the translation cache and later operation continue.
- `translation`: Changes cache invalidation so context changes are separated by the existing cache key and switching profiles or editing context settings no longer clears both tiers.

## Impact

- **Affected code:** `overglot-settings` (configuration schema, profile registry, validation, migration, paths, setup state), `overglot-app` (runtime configuration reload, settings UI, tray, CLI, control protocol, launch wrapper), `overglot-translation` (cache invalidation policy), and documentation under `docs/`.
- **Configuration:** a new owner-only `profiles/` directory under the XDG config root, an `active_profile` key in the global config, per-profile region/language/game-notes/advance-mode values, and a migration from the current single file. Provider, credentials, models, capture, timing, and overlay appearance remain global.
- **Dependencies:** no new runtime platform or service. The implementation reuses the existing TOML/serde configuration layer, tray, single-instance control socket, and CLI. The wrapper uses process execution and the existing control protocol.
- **Behavior:** the existing configuration becomes the `default` profile; selecting another profile applies it without an application restart and resets the current dialogue session; switching profiles does not clear the translation cache; an unknown profile prevents the wrapper from launching the game, while an Overglot startup failure warns and still launches the game.
- **Unchanged:** capture portal and PipeWire path, OCR engine and models, translation provider and prompt, region picker interaction, overlay rendering, hotkeys (out of scope), and transcript (out of scope).
