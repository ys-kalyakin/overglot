# Tasks

## 1. Profile data model and document types

- [x] 1.1 Add `Profile` and its versioned TOML document (name, general, region, setup, advance mode) in `crates/overglot-settings`, with defaults and validation; verify round-trip and missing-field tests in `crates/overglot-settings/tests/`
- [x] 1.2 Add slug generation, display-name validation, reserved `default`, and collision suffixes; verify unit tests for Unicode, spaces, slashes, control characters, empty names, and duplicate names
- [x] 1.3 Add version 2 and `active_profile` to `Config`, keeping the profile-owned fields as defaults for new profiles; verify parsing and serialization tests and that profile files own the effective values
- [x] 1.4 Extract the atomic owner-only TOML writer and add `0700` profile-directory creation; verify permission, failed-write, and old-file-preserved tests using a temporary directory
- [x] 1.5 Add the merge and split between the global `Config` and `Profile`; verify every field lands in the expected document and a merge/split round-trip

## 2. Profile registry and migration

- [x] 2.1 Add a profile registry that scans `profiles/*.toml`, resolves by display name or slug, lists slug/name/active/setup status, and reports invalid files; verify valid, invalid, and missing-profile tests
- [x] 2.2 Implement create, duplicate, rename, and delete, including default protection, unique names, copied confirmations, and deleting the active profile falling back to `default`; verify each rule with a test
- [x] 2.3 Implement `select_profile` with an atomic write of `active_profile`; verify an invalid profile or failed write leaves the previous selection active
- [x] 2.4 Implement version-1 migration: split the existing file, write `profiles/default.toml` first, back up `config.toml.v1.bak`, then write the version-2 global file; verify data preservation, retry after a partial failure, backup creation, and corrupt/missing profile fallback
- [x] 2.5 Wire `SettingsController` to load and merge the global and active profile and expose `config()`, `profile_summaries()`, `active_profile_slug()`, and profile operations; verify existing controller tests plus restart and profile-restoration tests
- [x] 2.6 Document the config/profile layout and migration in `README.md` and `docs/settings.md`; verify the documented paths and rollback steps match the migration test

## 3. Settings save split and setup

- [x] 3.1 Change `SettingsController::update` to split the edited merged `Config`, validate both documents, and write the profile before the global file; verify edits to profile and global fields land in the correct files, a validation failure keeps the old pair, and a write failure reports the error
- [x] 3.2 Record the draft's profile slug and refuse to save when the active profile changed externally; verify the stale-draft test reports the reload requirement
- [x] 3.3 Keep the restore-token refresh and auto-save behavior with the split save; verify existing auto-save and validation tests plus a profile/global split test
- [x] 3.4 Make region and language confirmation write the active profile while capture permission, credential, and models stay global; verify new, duplicated, and incomplete profile setup tests
- [x] 3.5 Update `page_for_field` and inline validation mapping for profile fields; verify each edited profile field maps to Profiles, Capture, Translation, or Overlay as designed

## 4. Runtime switch, control protocol, and cache

- [x] 4.1 Remove the cache clear from `Pipeline::settings_changed` while keeping the session reset; verify the cache survives a context change, the conversational context clears, and a switch-back cache hit works
- [x] 4.2 Add `ControlCommand::Profile(String)` with encode/parse, space-containing names, invalid-name rejection, and a synchronous reply path through the control server; verify protocol round-trip and success/error reply tests
- [x] 4.3 Add the runtime apply path using `select_profile`, the existing settings reload, `ensure_ready`, and tray refresh; verify a switch cancels in-flight work, does not restart capture, reloads OCR only on a source-language change, and leaves the old profile on error
- [x] 4.4 Show the active profile in the runtime status and tray title/tooltip; verify the tray status and menu tests
- [x] 4.5 Update the cache policy in `docs/translation.md` and the README cache section; verify the documented behavior matches the cache tests

## 5. Settings UI

- [x] 5.1 Add `SettingsPage::Profiles`, navigation ordering, the active-profile chip, and the Overview summary; verify page ordering, initial page, and header tests
- [x] 5.2 Build the Profiles page with the profile list, active marker, setup status, slug, and create/duplicate/rename/delete/select actions; verify each action and inline error display
- [x] 5.3 Implement save-before-switch, invalid-draft blocking, and external-switch detection/reload; verify dirty, clean, invalid, and externally changed profile tests
- [x] 5.4 Mark languages, game information, region, and advance mode as per-profile on their pages while keeping global sections distinct; verify the page help/label tests
- [x] 5.5 Update the Setup page for per-profile region and languages with global credential/models; verify setup facts and action tests
- [x] 5.6 Document the Profiles page, per-profile setup, and active-profile behavior in `docs/settings.md` and `docs/usage.md`; verify the documented flow matches the UI tests

## 6. Tray, CLI, and launch wrapper

- [x] 6.1 Add the tray profile list, Profiles submenu, active marker, and selection action; verify menu label and dispatch tests
- [x] 6.2 Add `overglot profiles` and `overglot profile <name>` with the running-instance requirement and clear errors; verify CLI parsing and temp-control-socket integration tests
- [x] 6.3 Add `overglot launch --profile <name> -- <command...>` with detached start, bounded socket wait, profile/resume/capture, unknown-profile failure, startup-failure fallback, and command passthrough; verify tests with a temporary script/socket; the manual Steam launch is part of the end-to-end check
- [x] 6.4 Update `--help`, `README.md`, and `docs/usage.md` for the CLI and launch wrapper; verify the documented commands run as written

## 7. Integration and verification

- [x] 7.1 Add an end-to-end test that migrates a version-1 config, switches between two profiles, verifies region/languages/notes/advance mode, and confirms the cache survives; verify it passes
- [x] 7.2 Run `cargo check --workspace`, `cargo test --workspace`, and `cargo clippy --workspace` where the project supports it; verify no failures
- [ ] 7.3 Perform the manual KDE check: switch profiles during a running game, verify overlay placement and languages, opening settings shows the correct Setup state, the tray and wrapper switch profiles, and the portal monitor limitation is documented; record the result
- [x] 7.4 Run `openspec validate add-game-profiles --strict`; verify it passes

## Workflow follow-up

- Archive the change with `openspec-archive-change add-game-profiles` after review and verification.
- Verify the archived specs and change status.
