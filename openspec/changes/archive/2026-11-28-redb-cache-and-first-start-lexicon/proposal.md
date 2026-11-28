# Proposal

## Why

The persistent translation cache is an append-only JSONL journal that must be fully replayed at startup, appends a duplicate line on every re-store, rewrites the whole file during compaction, and only truncates a corrupt tail — all symptoms of using a flat file as a keyed store. Separately, the OCR gibberish-filter lexicon is generated from an external repository at build time and embedded into the binary, so builds depend on a network fetch and release builds hard-fail without it, while end users pay ~345 KiB of binary size for data they could just as well install on first run like the OCR models already do.

## What Changes

- Replace the JSONL journal behind `TranslationCache` with a single-file embedded key-value store (redb, user-selected over SQLite) keyed by the existing SHA-256 fingerprint. Point writes become in-place updates, startup becomes an open instead of a full replay, and journal-specific compaction and tail-truncation code paths disappear. The two-layer design (bounded in-memory hot LRU + bounded persistent store), the `CacheKey` fingerprint, diagnostics, and the memory-only fallback are preserved.
- Add a one-time migration: on first open of the new store, import entries from an existing `translations.jsonl` (newest record per key wins, honoring limits) and remove the old journal.
- **BREAKING** (on-disk cache format only): the store file changes from `translations.jsonl` to `translations.redb`. Entries are migrated automatically; users who skip migration lose only cached translations.
- Install the English lexicon on first start from the **official upstream dictionary release**: the pinned `hunspell-en_US-2026.02.25.zip` from the `en-wl/wordlist` release (`source_repository`/`source_tag` already recorded in `data/lexicon.toml`). The app downloads the archive, verifies its pinned size and SHA-256, unpacks the `.aff`/`.dic` pair atomically under the XDG data directory, and consults the dictionary at runtime through the pure-Rust `spellbook` crate (a Hunspell-compatible checker) instead of an embedded word list. No project-hosted artifact is needed.
- Remove the build-time lexicon pipeline entirely: `build.rs` embedding, the `OVERGLOT_REQUIRE_LEXICON=1` release gate, the SCOWL generation script machinery, and the binary's copy of the word list. `scripts/fetch-lexicon.sh` is repurposed to download and verify the pinned archive for tests and CI.
- When offline or when the download fails, OCR fails open exactly as today (blocks kept, one-time warning) until the dictionary is available; the installation retries on later starts.

Assumptions recorded: the cache storage engine is redb per user decision (SQLite rejected); the translation cache stays a redb file while the dictionary stays a file pair plus an in-memory checker oracle — redb adds nothing to a static read-only word set and would require writing a custom affix expander; the dictionary source is the upstream `en_US` Hunspell archive per user decision (the `-large` variant and a self-hosted generated list were considered and rejected).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `translation`: The persistent-cache requirements change storage semantics — the store is an embedded KV store opened (not replayed) at startup, the byte-size bound is replaced by the entry-count bound (duplicates are impossible by construction), corruption recovery becomes "recreate empty instead of truncate tail", and a one-time migration from the JSONL journal is defined.
- `subtitle-ocr`: The "Lexicon availability and fail-open behavior" requirement changes the lexicon source from "bundled with the application" to the pinned, checksum-verified upstream dictionary archive installed on first start and consulted as the word oracle, with unchanged fail-open semantics and retry-on-next-start behavior.

## Impact

- `crates/overglot-translation/src/cache/persistent.rs`: rewrite the persistent store on redb (open/migrate, lookup, store, LRU prune, diagnostics); `cache/mod.rs` keeps the `TranslationCache` API. Workspace `Cargo.toml` gains `redb`; no provider or UI dependency changes.
- `crates/overglot-ocr/src/lexicon_install.rs` (new): download the pinned upstream dictionary archive, verify size + SHA-256, unpack `.aff`/`.dic` atomically; reuses the `Downloader`/`HttpDownloader` infrastructure from `models.rs`.
- `crates/overglot-ocr/src/lexicon.rs`: the word oracle becomes a `spellbook::Dictionary` loaded from the installed pair; fail-open path unchanged; filter logic and the injectable test seams stay untouched.
- `crates/overglot-ocr`: gains `spellbook` and a lean `zip` dependency; `build.rs`/`build/lexicon.rs` and their manifest parsing move into the new module; `models.rs` shares download/verify helpers.
- `crates/overglot-app/src/runtime/mod.rs` and `runtime/services.rs`: wire lexicon availability into OCR engine construction next to `ModelManager`; cache opening stays at `runtime/mod.rs:395-408` with the new path/extension.
- Release engineering: `.github/workflows/release.yml` loses the embed gate and the publish step — the app now downloads the upstream asset itself; `scripts/fetch-lexicon.sh` becomes a thin download-and-verify helper used by tests and CI.
- `crates/overglot-ocr/data/lexicon.toml`: pins the upstream archive URL, size, and SHA-256 alongside the existing provenance.
- Documentation: `docs/translation.md` (store format, migration), `docs/ocr.md` (first-start dictionary install, fail-open, retry), `docs/usage.md`, `docs/security.md`, `README.md`, `crates/overglot-ocr/data/README.md`.
- Tests: redb round-trip, cross-restart hit, LRU prune by entry count, JSONL migration, corrupt-DB recreation, memory-only fallback; dictionary download/install verification, checksum mismatch, offline fail-open, retry, unpack correctness, and the existing filter scenario tests re-run against the Hunspell-backed oracle.
