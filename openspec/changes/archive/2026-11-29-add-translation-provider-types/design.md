# Design

## Context

`overglot-core` already defines a `Translator` trait (`name()`, `translate`, `translate_stream`) and `overglot-translation` implements exactly one engine: `OpenAiTranslator` composed of `OpenAiClient` + `PromptBuilder`. `TranslationEngine` holds a single `Arc<dyn Translator>` and the cache; `CacheKey` (`overglot-translation/src/cache/mod.rs`) already hashes endpoint/model/context components, and `OpenAiConfig::provider_id()` (`overglot-settings/src/config.rs:222`) supplies the "stable provider identity" the cache uses for the `openai` engine — including the historical `deepseek` id that keeps old entries reachable.

Style presets, context lines, game notes, untrusted-text framing, and streaming are all implemented inside the prompt/stream path of the OpenAI engine. Plain-text engines cannot consume any of that, so per-engine behavior differs at the request-shaping level, not just at transport level.

Verified: no settings-UI or runtime code clears the translation cache on endpoint change — the app-settings scenario claiming "both tiers are cleared" was stale and this change aligns it with the translation spec's identity semantics (entries unreachable under a new identity, store never cleared).

## Goals / Non-Goals

**Goals:**
- Five engine kinds (`openai`, `bergamot`, `google`, `ollama`, `deepl`) behind the existing `Translator` trait, each with independent persisted settings.
- Ordered fallback chain with an overall per-line deadline; a single enabled engine behaves exactly like today.
- Engine-keyed cache identity with no store clearing on engine switch.
- Per-engine request semantics: instruction-capable vs plain-text.

**Non-Goals:**
- Load balancing, permanent failover, per-request engine choice.
- Bergamot model training or pivot translation.
- Auto-discovery of services; any network engine is explicitly configured.
- GPU acceleration or changes to capture/OCR/overlay.

## Decisions

### D1. Engine abstraction: keep the `Translator` trait, add a kind descriptor
`EngineKind` (enum: `openai | bergamot | google | ollama | deepl`) lives in `overglot-core` next to `Translator`. Each implementation returns its kind and a `supports(pair) -> bool` capability check. The dispatcher builds `Vec<Arc<dyn Translator>>` from configuration order. Alternatives considered: a second trait hierarchy per capability — rejected as over-engineering; one enum + capability method is enough for five kinds.

### D2. Fallback chain inside one translation request
`TranslationEngine` keeps the concurrency semantics it has today (one line = one request slot) but iterates the chain inside that slot: attempt engine N, on `TranslationError` (timeout, network, provider, unsupported pair) move to N+1 until success or chain exhaustion. One overall per-line deadline (the existing configurable deadline, default 5 s) wraps the whole chain — fallbacks share it rather than extending it. No retry within an engine beyond the existing bounded retry behavior; the chain is the retry. Alternatives: per-engine deadlines summed — rejected because they let a chain stall the overlay linearly; a fixed retry count per engine before falling through — rejected as redundant with the chain.

### D3. Streaming only where the engine streams
A line is streamed only while its current attempt streams. If a fallback attempt is taken (or the primary is plain-text), partial display stops and the line gets a final-only result; partial text already shown stays provisional exactly as today. `deepl`/`google`/`bergamot` never stream; `openai` and `ollama` do when enabled.

### D4. Cache identity: per-engine identity string
`CacheKey` gains an `engine` field (the engine identity string). Identities: `openai` keeps the existing `provider_id()` scheme unchanged (so existing entries survive); `ollama` → `ollama:<host>:<model>`; `deepl` → `deepl` (host tier does not change translations materially enough to split entries); `google` → `google`; `bergamot` → `bergamot:<source>-<target>:<model-package-id>`. Switching engines changes lookups' identity, never deletes rows. Fuzzy-similarity lookup continues to operate within one identity context, so a Bergamot entry is never served for an OpenAI-engine request.

### D5. Bergamot runs as a managed sidecar process
Recommendation: a small sidecar binary linking `bergamot-translator` (Marian-based, C++), communicating over stdio with a length-prefixed JSON protocol; the app spawns it lazily, sends translate requests, restarts it on crash. Models are downloaded to the XDG data directory like OCR models, keyed by language pair. Rationale: keeps the Rust build free of a C++ toolchain dependency, isolates native crashes from the UI process, and reuses the model-download/repair patterns already specced for OCR. Alternatives: FFI linking into the app — rejected (build complexity, crash domain); pure-Rust MT via `candle`/`rust-bert` — rejected (model compatibility with the Bergamot registry is unproven and quality/latency would differ). The protocol version travels in the handshake so a mismatched sidecar is an actionable error.

### D6. Google engine uses the credential-free web endpoint
Implement the public `translate.googleapis.com` text endpoint with no key: matches the zero-settings goal and keeps parity with what the user quoted. It is unofficial and may rate-limit or change; every failure is a normal engine failure that can fall through. The official Cloud Translation API (keyed) is left as a possible later kind, not speculative config surface today.

### D7. Ollama uses its native HTTP API, reusing the prompt pipeline
Native `/api/chat` against a configurable host (default `http://127.0.0.1:11434`) plus model name; `GET /api/tags` powers a model picker and the reachability diagnostic. `PromptBuilder` output (context, notes, style, untrusted framing) is reused verbatim; only the transport differs from `OpenAiClient`. Streaming uses Ollama's NDJSON stream.

### D8. DeepL REST v2 with the key-derived host
`/v2/translate`, `auth_key` decides free vs pro host (`api-free.deepl.com` vs `api.deepl.com`), target language from settings, source auto-detected unless configured. The key is stored as a `SecretString` like the OpenAI key (redacted from logs, resolved through the existing credential path).

### D9. Configuration layout and migration
```toml
[translation]
max_in_flight = 3
engines = ["openai"]          # ordered; first is primary

[translation.openai]          # existing fields unchanged
[translation.ollama]          # host, model, stream
[translation.deepl]           # api_key
[translation.google]          # (empty today, reserved)
[translation.bergamot]        # reserved; models managed as packages
```
Migration: an existing config maps to `engines = ["openai"]` with its current `[translation.openai]` block; unknown kinds in `engines` are dropped with a warning; missing blocks take defaults. Defaults reproduce today's behavior exactly (DeepSeek primary, no fallbacks).

### D10. Settings UI: kind picker + per-kind panel + chain ordering
The Translation page gains an engine-kind selector, a stacked per-kind settings panel, and an ordered list of enabled engines (add/remove/reorder) for the chain. Bergamot model management mirrors the OCR model-management section. All controls follow the existing debounced-save and inline-validation patterns.

## Risks / Trade-offs

- **Unofficial Google endpoint can break or rate-limit.** Mitigation: it is one engine among several; failures fall through the chain and are counted in diagnostics.
- **Bergamot sidecar adds a second process and model-download path.** Mitigation: protocol handshake with version check, lazy spawn, and reuse of proven OCR model-management UX; a missing/crashed sidecar is an engine failure, never a pipeline crash.
- **Cache growth across engines.** Multiple engines multiply distinct identities in the same bounded store; LRU eviction already bounds it. Accepted.
- **Fallback can mask a broken primary.** Diagnostics expose per-line served engine and per-engine failure reasons, so a silently degraded primary is visible.
- **Overall deadline may starve deep chains** (5 s default across 3+ engines). Mitigation: the deadline is configurable; UI copy explains that wider chains need a larger deadline.
