# Design

## Context

See `proposal.md` for motivation. The existing `openai` engine already owns endpoint/model configuration, request construction, SSE parsing, retries, timeout handling, output hygiene, and cache identity. GigaChat is OpenAI-like at the wire level, but it is not a clean preset: authentication is OAuth with a 30-minute access token, the endpoints require a Russian trust root, the chat schema requires a positive temperature and at most one leading system message, and the model catalog is GigaChat-specific. A preset would put those differences into the generic OpenAI client and would keep GigaChat from coexisting with DeepSeek in the fallback chain.

`reqwest` 0.13 uses rustls in this workspace, and its `add_root_certificate` API can add a provider-specific root without changing global trust. `uuid` is already in the dependency graph.

## Goals / Non-Goals

**Goals:**

- Make GigaChat a first-class translation engine with its own persisted settings.
- Keep GigaChat credentials, endpoint, model, OAuth lifecycle, and trust root independent of every other engine.
- Allow GigaChat and the OpenAI-compatible engine to coexist in the fallback chain.
- Make model choice explicit and part of the cache identity.
- Reuse the existing chat/SSE/retry/hygiene/cache machinery where it is genuinely shared.

**Non-Goals:**

- Corporate/B2B OAuth scopes or client-ID/secret exchange in the UI.
- Live model discovery or automatic model benchmarking.
- Token-by-token display guarantees; the server may buffer SSE chunks.
- Moving the existing prompt-context/timeout settings out of `translation.openai`.
- Changing the default engine chain.

## Decisions

### Add a separate `EngineKind::GigaChat`, not a preset

Add `GigaChat` to `EngineKind` with its own display name, string form, streaming capability, and `FromStr` round-trip. Add `GigaChatConfig` under `TranslationConfig` and `RawGigaChat` under `RawTranslation`.

Alternative: reuse `EngineKind::OpenAi` with `ProviderPreset::GigaChat`. Rejected because the generic OpenAI client would need GigaChat-only auth, CA, request-body, and model branches; because the single OpenAI-compatible slot would prevent DeepSeek + GigaChat fallback; and because the user explicitly requires a first-class model choice. The cost is a new config/client/UI path, accepted now while no implementation exists.

### Configuration shape

Add `[translation.gigachat]`:

- `auth_key: Option<SecretString>` — the Sber authorization key (Base64 of client ID and secret).
- `model: String` — defaults to `GigaChat-2-Max`; must not be empty or whitespace-only.

The endpoint is the compile-time constant `https://api.giga.chat/v1`; it is not user-editable, so a GigaChat authorization key cannot be sent to an arbitrary host. There is no `extra_body` and no `base_url` in this block.

The existing prompt-context settings (`translation.openai.context_lines`, `min_context_chars`) and timeout (`translation.openai.timeout_ms`) are already shared with Ollama and remain shared with GigaChat. Moving them to a neutral block is out of scope; the UI labels them as translation-wide context/timeout controls.

`engine_identity(EngineKind::GigaChat)` returns `"gigachat"`; `engine_model` returns the selected model. The existing cache key therefore includes both the engine identity and the model. Switching models does not clear entries; switching back makes them reachable.

`primary_engine_ready` treats GigaChat as ready only when an authorization key is resolved and the model is non-empty.

### Dedicated credential resolution

Add `resolve_gigachat_credential()` that checks `GIGACHAT_AUTH_KEY` and `GIGACHAT_CREDENTIALS` before the config value. The generic `TRANSLATION_API_KEY`/`DEEPSEEK_API_KEY` values must not be used for GigaChat. The resolved secret is added to redactions and masked in the UI. OAuth access tokens stay in memory only.

Missing credentials disable GigaChat with the existing actionable credential state; capture, OCR, and other engines continue, and the fallback chain can still use them.

### New GigaChat client and shared wire helpers

Add a `gigachat` module in `overglot-translation` with `GigaChatClient` and `GigaChatTranslator`. `GigaChatTranslator` wraps the client with the existing `PromptBuilder`, implements `Translator`, returns `EngineKind::GigaChat`, and declares streaming.

Move the shared `ChatMessage`, `ChatCompletion`, and `Usage` types and the SSE line parser from the OpenAI module into crate-private shared helpers used by both clients. `OpenAiClient` keeps its existing behavior; no GigaChat conditionals are added to it. The shared parser recognizes `data:`, `delta.content`, `finish_reason`, and `[DONE]`.

GigaChat requests use:

- `model`, `messages`, `temperature: 0.1` (the schema requires a positive value), `max_tokens: 512`, and `stream`.
- `Authorization: Bearer <access token>` and `Accept: text/event-stream` when streaming.
- No DeepSeek `thinking`, no generic `extra_body`, no `update_interval`.

`PromptBuilder` already emits one system message first and puts subtitle text and optional notes in the user message; the client does not add another system message. Output hygiene already strips `<subtitle>` wrappers and labels, so GigaChat needs only regression coverage, not new stripping logic.

### OAuth token provider with single-flight refresh

Add `GigaChatTokenProvider` holding the authorization key, a scoped `reqwest::Client`, and a `tokio::sync::Mutex<Option<CachedToken>>`.

`access_token()` returns a cached token when it expires more than 60 seconds in the future; otherwise it performs the OAuth exchange while holding the lock, so concurrent requests do not stampede the endpoint. The OAuth request is:

- `POST https://ngw.devices.sberbank.ru:9443/api/v2/oauth`
- `Authorization: Basic <authorization key>`
- `RqUID: <uuid v4>`
- form body `scope=GIGACHAT_API_PERS`

The response's `access_token` and `expires_at` (epoch milliseconds) are cached. If `expires_at` is absent or invalid, use a conservative 25-minute lifetime. On a `401` from the chat endpoint, invalidate the cached token, refresh once, and retry once; a second `401` becomes a provider error.

Alternative: use `gigachat-rust` or `gigalib`. Both are alpha/stale, pin `reqwest` 0.12 (duplicating the HTTP stack), and still require CA and model UI work. A small token provider on the existing client is smaller and keeps one TLS stack.

### Scope the Russian trust root to the GigaChat client

Bundle the Russian Trusted Root CA as a PEM asset in `overglot-translation` and include it at compile time. Build the GigaChat `reqwest::Client` with `add_root_certificate`; pass that same client to both the OAuth provider and the chat client. Other engines keep the existing default client and trust store.

Record the CA source URL, SHA-256 fingerprint, and expiry (2032) next to the asset. Add a live handshake test against the OAuth and chat endpoints and a fingerprint test.

### Runtime wiring

Extend `build_engine` with `EngineKind::GigaChat`: resolve the GigaChat credential, build the scoped client and token provider, construct `GigaChatClient` and `GigaChatTranslator`, and add the secret to redactions.

Replace `BuiltEngine`'s `client: Option<OpenAiClient>` with a small `WarmupClient` enum (`OpenAi`, `GigaChat`). `load_translation` warms up whichever engine is active; a failed warmup remains non-fatal.

Add GigaChat to the instruction-capable match in `pipeline/state.rs` and to any exhaustive `EngineKind` matches. The engine chain remains ordered and the default chain stays `[EngineKind::OpenAi]`.

### Settings panel

Add `gigachat_engine_panel` as a separate panel, dispatched from `translation_engine_column`:

- Read-only canonical endpoint.
- Masked authorization-key control with save/remove, using a separate input buffer from the OpenAI key.
- Model combo box with the curated list plus a custom text field.
- Status/credential summary using `resolve_gigachat_credential`.
- No base URL, `api_key_required`, or `extra_body` controls.

The engine list/fallback UI already iterates `EngineKind`; GigaChat appears automatically once the enum and display name exist. Ensure adding or removing GigaChat does not overwrite other engines' settings. The overview credential row must include GigaChat when it is in the chain.

### Model selector

Maintain the current GigaChat chat models:

`GigaChat-2`, `GigaChat-2-Max`, `GigaChat-2-Pro`, `GigaChat-3-Lightning`, `GigaChat-3-Pro`, `GigaChat-3-Ultra`.

The combo box offers these plus a "Custom" option. `GigaChat-2-Max` is the default when no model is stored. Empty or whitespace-only values are rejected by validation. The live `/models` list is not fetched in this change; a custom value covers model drift.

## Risks / Trade-offs

- **Bundled CA trust**: the Russian root is a new trust anchor in the binary; a wrong or compromised root would affect GigaChat traffic. → Pin the fingerprint, document the source and expiry, scope it to one client, and add a TLS handshake test.
- **CA chain behavior with rustls**: the root alone worked with curl, but reqwest's verifier may treat custom roots differently. → Verify the live OAuth and chat handshakes; if needed, use the bundled root as the only root for this client and cover it with an integration test.
- **Free-tier latency spikes**: the benchmark saw 20–30 s outliers on some prompts. The shared 5 s timeout may abort otherwise valid requests. → Keep the timeout configurable, document recommended values, and rely on the existing retry path; no unbounded GigaChat-specific retry.
- **Curated model list drift**: Sber can add or remove models. → Keep the custom value path and update the list with release notes; do not make the selector depend on a successful `/models` call.
- **Authorization-key format**: users may paste a client ID/secret pair instead of the Base64 authorization key. → Label the field explicitly and surface the OAuth error; client-ID/secret exchange is out of scope.
- **Streaming appearance**: GigaChat may buffer SSE chunks and deliver the translation at the end. → The overlay already handles a final full translation; do not promise token-by-token display.
- **Extra engine surface**: a separate engine means more config, UI, and exhaustive matches than a preset. → Keep the client focused, share wire helpers, and cover the new enum arm with tests.
- **Shared context/timeout naming**: GigaChat reads settings stored under `translation.openai`, which is misleading. → Document the sharing now; a neutral settings block is a separate refactor.

## Migration Plan

- Existing configs deserialize with `[translation.gigachat]` defaults; the default engine chain remains `[EngineKind::OpenAi]`.
- The new engine is additive. Adding GigaChat to the chain does not alter other engines' settings.
- Rollback requires removing `gigachat` from the stored engine chain before running an older binary; the `[translation.gigachat]` block can remain unused.
- No database or cache migration is needed; the new cache identity is additive.

## Open Questions

None. Live model discovery, corporate scopes, and client-ID/secret exchange are explicitly deferred; the curated list plus custom value covers the requested model choice.
