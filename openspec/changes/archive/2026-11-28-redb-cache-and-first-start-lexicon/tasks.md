# Tasks

## 1. redb persistent store

- [x] 1.1 Add `redb` to the workspace and to `crates/overglot-translation` `Cargo.toml`; verify `cargo build -p overglot-translation` succeeds with no other code changes.
- [x] 1.2 Rewrite `crates/overglot-translation/src/cache/persistent.rs` on redb per design D1–D2: fingerprint-keyed table, 8-byte `last_used_ms` prefix + JSON record value, in-memory `fingerprint → last_used_ms` map, lookup with write-back, single-commit `store`, entry-count prune, `0700`/`0600` permissions, corrupt-file recreation, and `flush()`; keep the `PersistentStore`/`PersistentCacheConfig` API surface used by `TranslationCache`. Verify with `cargo test -p overglot-translation cache::` and confirm `persistent_len`/`persistent_bytes`/`persistence_error` diagnostics still report.
- [x] 1.3 Implement legacy migration per design D3: when the redb file is absent and `translations.jsonl` exists, import newest-record-wins within the entry limit, remove the journal only after a successful commit; skip silently when no journal exists. Verify with a test: journal fixture → open new store → entries served, journal removed; and a second start makes no migration attempt.
- [x] 1.4 Add/adjust tests in `crates/overglot-translation`: persistence round-trip, cross-open (restart) hit, LRU prune at the entry limit, oversized-store prune at startup, corrupt-file recreation, unwritable-path memory-only fallback, abrupt-termination semantics (no partial entry visible), migration cases from 1.3, permissions on created dir/file. Verify `cargo test -p overglot-translation`.
- [x] 1.5 Update `default_translation_cache_path()` in `crates/overglot-settings/src/paths.rs` to `translations.redb`; verify `TranslationCache::open` in `crates/overglot-app/src/runtime/mod.rs` needs no further changes and `cargo build -p overglot-app` succeeds.

## 2. Dictionary installer and runtime loading

- [x] 2.1 Pin the upstream archive in `crates/overglot-ocr/data/lexicon.toml`: `artifact_url` = the `hunspell-en_US-2026.02.25.zip` release asset, `size` = 187271, `sha256` = `ac8e73310e951d88c52c2cf2ba54ceaca34f8486a81630ac8a75dc5f931179f9`; reshape the manifest parser around the archive and update `data/README.md` provenance. Verify the manifest parses with the pinned facts.
- [x] 2.2 Rework the installer on the archive flow: download via the shared `download_verified`, verify size + SHA-256, unpack `.aff`/`.dic` through a lean `zip` dependency into `$XDG_DATA_HOME/overglot/lexicon/` atomically, verify-before-download, retry on later starts. Unit tests with a fixture archive: success, checksum mismatch discards, offline installs nothing, already-installed skips the network, missing unpacked files are restored from the archive.
- [x] 2.3 Convert `crates/overglot-ocr/src/lexicon.rs` to the spellbook oracle: `init_installed` loads a `spellbook::Dictionary` from the installed pair, the `is_word` oracle consults `dict.check` on lowercased tokens, fail-open with one-time warning until initialized, filter logic and `verdict_with`/`block_signals_with` seams untouched. Re-run the recorded-corpus scenario tests against the new vocabulary. Verify `cargo test -p overglot-ocr`.
- [x] 2.4 Repurpose `scripts/fetch-lexicon.sh` to download and verify the pinned archive for tests/CI (drop the SCOWL/git/python machinery); remove the stale `data/en-35.txt`; tests obtain the pair from the archive with skip-if-missing behavior preserved.
- [x] 2.5 Keep the runtime wiring current: `ensure_lexicon` installs the archive and initializes the oracle before OCR engine construction in `crates/overglot-app/src/runtime/services.rs`; offline or failure keeps OCR working with fail-open. Re-verify with the runtime services tests.

## 3. Release pipeline and docs

- [x] 3.1 Update `.github/workflows/release.yml`: remove the lexicon cache/fetch/publish steps entirely — the release build no longer depends on any lexicon data and the app downloads the upstream asset itself. Verify the YAML parses and the remaining steps match the implemented behavior.
- [x] 3.2 Update docs for the final design: `docs/translation.md` (store format, migration, entry-count bound), `docs/ocr.md` (first-start dictionary install from the upstream archive, fail-open, retry), `docs/usage.md`, `docs/security.md`, `README.md`, `crates/overglot-ocr/data/README.md`. Verify each documented path/command matches the implemented behavior.

## 4. Integration verification

- [x] 4.1 Full workspace check: `cargo test --workspace` and `cargo clippy --workspace -- -D warnings` pass; binary size delta noted (lexicon text removed vs redb + spellbook added).
- [ ] 4.2 End-to-end cache check: run the app, translate a repeated phrase, restart, confirm the second start serves the cached translation with no provider request and the diagnostics count a persistent-store hit; then delete the `.redb` file and confirm a corrupt/missing store does not block startup.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived result.
