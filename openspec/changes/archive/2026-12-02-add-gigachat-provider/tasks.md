# Tasks

## 1. Core and configuration

- [x] 1.1 Add `EngineKind::GigaChat` with `as_str`, `FromStr`, `display_name`, `streams`, `ALL`, `Display`, and round-trip tests; verify `cargo test -p overglot-core`.
- [x] 1.2 Add `GigaChatConfig` and `RawGigaChat` with a secret `auth_key` and a `model` defaulting to `GigaChat-2-Max`; add `translation.gigachat` defaults and serde round-trips; verify `cargo test -p overglot-settings`.
- [x] 1.3 Add GigaChat to `engine_identity`, `engine_model`, `primary_engine_ready`, validation, and the raw/default config paths; verify empty-model, missing-key, preservation, and model-cache-identity tests.
- [x] 1.4 Add `resolve_gigachat_credential` with `GIGACHAT_AUTH_KEY`/`GIGACHAT_CREDENTIALS` precedence and ensure generic/DeepSeek keys are never used for GigaChat; verify env-precedence and isolation tests.
- [x] 1.5 Add the curated GigaChat model list and default-selection helper; verify tests cover the six known models, the default, and preservation of a custom value.

## 2. GigaChat transport

- [x] 2.1 Add the direct `uuid` dependency with the `v4` feature and bundle the Russian Trusted Root CA PEM asset with its source, SHA-256 fingerprint, and expiry documented; verify the certificate and fingerprint tests pass.
- [x] 2.2 Extract the shared chat message/completion/usage types and SSE line parser from the OpenAI client into crate-private helpers; verify all existing OpenAI client tests still pass.
- [x] 2.3 Implement `GigaChatTokenProvider` with the OAuth request (`RqUID`, Basic authorization key, `GIGACHAT_API_PERS`), a single-flight in-memory token cache, 60-second expiry skew, and refresh before expiry; verify wiremock tests cover request headers/form, token reuse, and expiry refresh.
- [x] 2.4 Implement `GigaChatClient` with the canonical endpoint, scoped CA client, Bearer access token, positive temperature, `max_tokens: 512`, streaming, and one-shot 401 refresh/retry; verify wiremock tests cover the request body, missing provider-specific fields, 401 refresh, repeated 401, and OAuth failure.
- [x] 2.5 Implement `GigaChatTranslator` with `PromptBuilder`, `EngineKind::GigaChat`, streaming, and existing output hygiene; verify translator tests and a `<subtitle>` wrapper regression test.
- [x] 2.6 Add an ignored live integration test that performs OAuth and a translation when `GIGACHAT_AUTH_KEY` is set; verify it skips cleanly without the key and document the command.

## 3. Runtime, settings UI, i18n, and docs

- [x] 3.1 Wire `EngineKind::GigaChat` into `build_engine`, build the scoped client/token provider, resolve the credential, and add the secret to redactions; verify the app builds and a missing key disables only GigaChat while capture/OCR continue.
- [x] 3.2 Replace the single warmup client with a `WarmupClient` enum and warm up the active OpenAI or GigaChat engine; verify the existing OpenAI warmup behavior and the new GigaChat path with tests.
- [x] 3.3 Add GigaChat to the instruction-capable and any exhaustive `EngineKind` matches; verify cache keys include the model and switching models does not clear entries.
- [x] 3.4 Add a separate GigaChat settings panel with a read-only endpoint, dedicated masked authorization-key control, model combo box, custom model value, status, and credential summary; verify manual panel behavior and existing settings-page tests.
- [x] 3.5 Ensure GigaChat and the OpenAI-compatible engine can both be added to the fallback chain without overwriting each other's endpoint, key, or model; verify the corresponding settings/runtime tests.
- [x] 3.6 Add Russian and English catalog entries for the GigaChat engine, endpoint note, authorization key, model selector, custom option, and credential errors; verify the i18n catalog completeness test.
- [x] 3.7 Update the bilingual translation and settings guide plus the README provider list with GigaChat setup, authorization key, model choice, free-tier latency caveat, and fallback coexistence; verify `scripts/check-docs-parity.sh` and `scripts/build-docs.sh`.

## 4. Integration verification

- [x] 4.1 Run `cargo fmt --all --check`, `cargo check --workspace`, and `cargo test --workspace`; verify all three commands pass.
- [ ] 4.2 With a free GigaChat token, smoke-test OAuth, a `GigaChat-2-Max` translation, model switching, restart persistence, a missing-key error, and a chain containing both GigaChat and OpenAI; verify each behavior in the running app.
- [ ] 4.3 Build the release artifact and confirm no new native TLS/runtime library was added; verify the binary starts and the existing release checks pass.
