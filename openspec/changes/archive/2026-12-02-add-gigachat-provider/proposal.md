# Proposal

## Why

GigaChat is available to the user through free API tokens and measured faster than the current DeepSeek provider on the project's translation fixtures (p50 341 ms vs 638 ms for the best quality/speed model). The existing `openai` engine cannot use it cleanly: it sends a static Bearer key, while GigaChat requires an OAuth access token and a Russian trust root. GigaChat also differs from OpenAI in its chat contract (positive temperature, one system message first, GigaChat-specific fields) and needs an explicit model choice. Folding those differences into the generic OpenAI client as a preset would add provider conditionals and would keep GigaChat and DeepSeek from coexisting in the fallback chain.

## What Changes

- Add `gigachat` as a first-class translation engine (`EngineKind::GigaChat`) alongside `openai`, `ollama`, `deepl`, `google`, and `bergamot`. It gets its own persisted `[translation.gigachat]` settings block.
- Add a dedicated persisted GigaChat authorization key, separate from every other provider's key, so switching engines preserves all credentials.
- Add required model selection: a selector with the known GigaChat chat models plus an editable custom value. Default to `GigaChat-2-Max`; reject an empty model.
- Acquire and refresh GigaChat OAuth access tokens from the authorization key. Keep access tokens in memory only, refresh before expiry and once on HTTP 401, and never log or persist them.
- Trust the Russian Trusted Root CA only for the GigaChat HTTP client; do not change global trust or other engines.
- Add a dedicated `GigaChatClient` and `GigaChatTranslator`. Reuse shared chat types, SSE parsing, timeout, retry, output-hygiene, cache, and fallback machinery; keep `OpenAiClient` free of GigaChat conditionals.
- Allow GigaChat and the OpenAI-compatible engine to be enabled together in the fallback chain. Cache identity includes the GigaChat model.
- Do not add a GigaChat SDK: the available Rust crates are alpha/stale and use a duplicate `reqwest` 0.12 stack. Use the project's existing `reqwest` 0.13 client.

Out of scope: corporate/B2B OAuth scopes, client-ID/secret exchange in the UI, live model discovery from `GET /v1/models`, token-by-token display guarantees, and moving the shared prompt-context/timeout settings out of their existing configuration location.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `translation`: add the GigaChat engine, its chat contract, OAuth credential/token lifecycle, GigaChat-scoped trust, required model selection, model-based cache identity, and coexistence with other engines in the fallback chain.
- `app-settings`: add a separate GigaChat settings panel, a dedicated authorization key, a model selector with validation, fallback-chain participation, and preservation of every other engine's settings.

## Impact

Affected code: `overglot-core` (`EngineKind`), `overglot-settings` (`GigaChatConfig`, raw config, credentials, validation, engine identity), `overglot-translation` (new GigaChat module, shared chat/SSE helpers, OAuth token provider, scoped CA), `overglot-app` (runtime wiring, settings panel, cache identity), `overglot-i18n` (Russian and English labels), and bilingual user docs.

Dependencies: `reqwest` 0.13 stays; add a direct `uuid` dependency (already present transitively) for the OAuth `RqUID`. No native libraries and no new HTTP stack, so release assets remain self-contained.

Security: the authorization key is a secret and follows existing masking/redaction rules; OAuth access tokens are never persisted. The bundled root CA is scoped to the GigaChat client only.
