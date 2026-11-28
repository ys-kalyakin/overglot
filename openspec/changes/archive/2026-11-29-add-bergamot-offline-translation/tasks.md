# Tasks

## 1. Model catalog and package plan

- [x] 1.1 Extend the package registry schema in `crates/overglot-bergamot/src/models.rs`: package id, model/vocabulary/shortlist wiring, and license attribution; verify parsing tests cover the new fields and a package without an id.
- [x] 1.2 Pin the catalog in `crates/overglot-bergamot/data/registry.toml` for `en-ru` and `ja-en` from Mozilla Remote Settings, recording each file's URL, byte size, SHA-256, package id, wiring, and MPL-2.0 attribution; verify the bundled catalog parses, ids are unique, and every entry is fully hashed and wired.
- [x] 1.3 Implement `package_plan(pair)` returning a direct package, a pivot pair through English, or unavailable; verify direct preference, full pivot, one missing leg, and an unpublished pair.
- [x] 1.4 Keep the plan exposed to the app runtime for readiness, the settings rows, diagnostics, and the `bergamot:<source>-<target>:<package-ids>` cache identity; verify `overglot-app` tests cover `en-ru`, `ja-ru`, and an unknown pair.

## 2. translateLocally model layout

- [x] 2.1 Change the package install directory to `$XDG_DATA_HOME/overglot/bergamot/translateLocally/<pair>/`; generate `config.intgemm8bitalpha.yml` and `model_info.json` from the registry; include both in the hashed manifest. Verify unit tests assert the paths, config keys (`relative-paths`, `models`, `vocabs`, `shortlist`, `gemm-precision`), `model_info.json` fields, and the manifest contents.
- [x] 2.2 Make `status`/`verify` require the generated files, keep repair replacing only broken files, and keep removal deleting the package directory; verify tests for corruption after install, an older manifest, partial installs, repair, and removal.
- [x] 2.3 Document the translateLocally model layout, generated metadata, installed paths, and repair/removal in `docs/translation.md`; verify the documented paths match the tests.

## 3. Prebuilt engine binary (download by button)

- [x] 3.1 Replace `crates/overglot-bergamot/data/native.toml` with `data/engine.toml`: per-platform upstream `.deb` URL, byte size, SHA-256, archive member path, extracted binary size/SHA-256, and attribution. Verify the bundled catalog parses and every field is validated.
- [x] 3.2 Implement `.deb` extraction (ar → `data.tar.gz` → tar member), binary size/SHA verification, atomic install to `$XDG_DATA_HOME/overglot/bergamot/bin/translateLocally` with mode `0755`, and reuse of a matching installed binary. Verify with an in-memory `.deb` fixture, checksum/size mismatches, a missing member, an offline download, and a missing platform.
- [x] 3.3 Resolve the engine from `OVERGLOT_BERGAMOT_ENGINE`, the installed path, or next to the executable; a missing engine reports the download action. Remove `libloading`, the C-ABI loader, and the release build script from the plan.
- [x] 3.4 Replace the settings native-library state with the engine-binary state; **Скачать движок** downloads with progress and checksum verification, reports installed/downloadable/manual/error, and never reads a bundled binary. Verify the state-machine and page tests.
- [x] 3.5 Document the engine download, the no-bundle rule, the environment override, the runtime dependencies, and the third-party notices in `docs/translation.md`, `docs/settings.md`, and `NOTICE.md`.

## 4. Native-messaging sidecar

- [x] 4.1 Replace the custom protocol messages with the Firefox native-messaging schema: `Translate` request (`id`, `command`, `data.src/trg/text`), success (`data.target.text`), error, and ignored `update` frames; verify framing and parsing tests.
- [x] 4.2 Spawn `translateLocally -p` with isolated `XDG_DATA_HOME`/`XDG_CONFIG_HOME`, stdin/stdout pipes, and a generated `translateLocally.conf` (`cpu_cores`, `workspace`, `cache_translations=false`); keep one process, serialize requests, and restart once after a crash. Verify with a fake native-messaging binary.
- [x] 4.3 Make `BergamotTranslator` require the planned packages and send one request for the requested pair; translateLocally performs the pivot. Keep the cache identity and diagnostics. Verify direct preference, delegated `ja→ru`, missing legs, unavailable pairs, and `supports`.
- [x] 4.4 Replace the custom sidecar binary and fake with the translateLocally fake; remove the native loader, the ABI tests, and the custom sidecar binary from the crate. Verify the full e2e suite and one ignored real-engine test.
- [x] 4.5 Update `docs/translation.md` for the native-messaging protocol, isolated XDG paths, auto-pivot, measured latency/RSS, and the pivot-quality caveat.

## 5. Settings and integration

- [x] 5.1 Rename the settings engine UI and wire the engine download worker, progress, refresh, and error states; verify the page/state tests.
- [x] 5.2 Keep the package plan, per-package download/repair/remove, and readiness reflecting both pivot legs; verify the planned rows and actions.
- [x] 5.3 Update `docs/settings.md` for the engine download, package plan, paths, and the no-bundle behavior.

## 6. Verification

- [x] 6.1 Run `cargo fmt --all -- --check`, `cargo check --workspace`, `cargo test --workspace`, and `cargo clippy --workspace --all-targets`; verify all pass.
- [x] 6.2 Run `openspec validate add-bergamot-offline-translation --strict`; verify it passes.
- [ ] 6.3 Perform the manual offline check: download the engine through the button, install `ja-en` and `en-ru`, disconnect the network, confirm `ja→ru` translates through the delegated pivot, then break the engine path and confirm the actionable error and fall-through.
