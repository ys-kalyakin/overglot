# Tasks

## 1. Core engine kinds and configuration

- [x] 1.1 Add `EngineKind` and the engine descriptor (kind, display name, `supports(pair)`, `streams()`) to `overglot-core` next to the `Translator` trait; verify unit tests for kind parsing, display names, and capability checks.
- [x] 1.2 Restructure `TranslationConfig` in `overglot-settings` into the ordered `engines` list plus per-engine blocks (`openai` unchanged, new `ollama`, `deepl`, `google`, `bergamot`), with defaults reproducing today's behavior; verify defaults and validation-range unit tests.
- [x] 1.3 Add configuration migration: existing configs map to `engines = ["openai"]` with the current `openai` block, unknown kinds are dropped with a warning, missing blocks take defaults; verify migration round-trip tests including a legacy config and an unknown-kind config.
- [x] 1.4 Extend credential handling to the DeepL key (`SecretString`, redaction in logs and diagnostics); verify redaction tests.

## 2. Dispatcher and fallback chain

- [x] 2.1 Extend `TranslationEngine` to hold the ordered engine chain and iterate attempts inside one request slot, falling through on `TranslationError`; verify unit tests for fall-through on timeout, network, provider, and unsupported-pair errors.
- [x] 2.2 Bound the whole chain with one overall per-line deadline shared by every attempt; verify a test where a slow first engine and a working fallback complete inside the deadline and a fully stalled chain fails within it.
- [x] 2.3 Keep per-request fallback semantics: a later line starts from the primary again and the chain order is never changed automatically; verify runtime tests for repeated lines and order stability.
- [x] 2.4 Restrict streaming to attempts whose engine streams, keeping provisional-partial and final-replacement behavior; verify tests for a plain-text primary with streaming enabled and for a fallback after partial text was shown.
- [x] 2.5 Tag `TranslationOutcome` and slot delivery with the serving engine kind; verify that a cached hit and a translated result both carry their engine.

## 3. Engines

- [x] 3.1 Implement the `ollama` engine on the native HTTP API (`/api/chat`, `GET /api/tags`) reusing `PromptBuilder` for context, notes, style, and untrusted-text framing, with NDJSON streaming; verify unit tests against a fake server for translation, streaming, model listing, and unreachable-server failure.
- [x] 3.2 Implement the `deepl` engine on REST `/v2/translate` with the key-derived free/pro host and missing-key disabled state; verify unit tests against a fake server for authenticated translation, the missing-key error, and language-pair mapping.
- [x] 3.3 Implement the `google` engine on the credential-free web endpoint sending only source text and the language pair; verify unit tests against a fake server for translation, rate-limit failure treated as an engine failure, and unsupported-pair handling.
- [x] 3.4 Implement the `bergamot` sidecar: length-prefixed stdio protocol with a versioned handshake, lazy spawn, crash restart, and XDG-data model packages keyed by language pair; verify unit tests for the protocol, handshake mismatch, missing package, and crash recovery against a fake sidecar process.
- [x] 3.5 Add the sidecar binary that links `bergamot-translator`, loads model packages, and serves translate requests; verify a build test and an end-to-end translation against a packaged model if available in CI, otherwise a stub-model integration test.
- [x] 3.6 Add model-package download, repair, and removal following the OCR model-management patterns; verify unit tests for download placement, repair, removal, and the unavailable state while a package is missing.

## 4. Cache identity

- [x] 4.1 Add the engine identity to `CacheKey` with the per-engine identity strings (D4) and thread it through store, lookup, similarity index, and persistence; verify unit tests that entries under different engine identities never collide and similarity never crosses identities.
- [x] 4.2 Preserve existing `openai` identities including the historical `deepseek` id so old entries stay reachable; verify a test that pre-migration entries are served for the unchanged `openai` configuration.
- [x] 4.3 Verify that engine switching and chain fall-through never delete or clear store entries; verify a runtime test that switching engines back and forth serves each engine's own entries.

## 5. Settings UI

- [x] 5.1 Add the engine-kind selector with per-kind stacked panels on the Translation page, following debounced save and inline validation; verify page tests for selection, per-kind fields, validation errors, and live application without restart.
- [x] 5.2 Add the fallback-chain editor: enable engines, order them, show the primary, default to a single engine; verify page tests for ordering, disabling, defaults, and live application.
- [x] 5.3 Add the Bergamot model-management section mirroring OCR model management (download, repair, remove, unavailable state); verify page/setup tests for each action and the missing-package state.

## 6. Diagnostics

- [x] 6.1 Expose per-line served engine, fallback attempt counts, and per-engine failure reasons in runtime status; verify runtime tests for each counter and reason.
- [x] 6.2 Expose local-engine reachability: Ollama server state and Bergamot package availability; verify tests for reachable, unreachable, and missing-package states.

## 7. Documentation

- [x] 7.1 Update `docs/translation.md` (or the translation section of `README.md`) with engine types, per-engine setup, the fallback chain, and the deadline interaction; verify documented behavior matches the runtime tests.
- [x] 7.2 Update `docs/settings.md` and `docs/usage.md` with the Translation page layout, chain editor, and Bergamot model management; verify documented flow matches the settings tests.

## 8. Integration and verification

- [x] 8.1 Run `cargo fmt --all -- --check`, `cargo check --workspace`, and `cargo test --workspace`; verify all pass.
- [x] 8.2 Run `cargo clippy --workspace --all-targets` and fix any new warnings in the changed crates; verify it passes.
- [x] 8.3 Run `openspec validate add-translation-provider-types --strict`; verify it passes.
- [ ] 8.4 Perform the manual check: run with Bergamot only and no network, confirm offline translation; then enable the chain `openai → bergamot`, break the OpenAI endpoint, and confirm lines fall through with diagnostics showing the fallback. Record the result in the change notes.
