# Design

## Context

See `proposal.md` for motivation and the delta specs for required behavior.

The current path is:

```text
pipeline (settle) -> TranslationService -> Translator -> DeepSeekClient
    -> POST /chat/completions (stream=false) -> final String -> pipeline -> overlay
```

Relevant constraints found in the code:

- `overglot-core::Translator` returns one `Result<String, TranslationError>`.
- `overglot-app::TranslationService` runs up to `max_in_flight` Tokio tasks and returns one `TranslationEvent` per request.
- `PipelineAction::Translate` carries the request, cache key, and `TranslationTag`; `PipelineEvent::TranslationResult` carries the final text back.
- `Pipeline::panel_content` renders a pending line as `PanelEntry::pending(source)`, so partial text has no representation today.
- `overglot-settings` serializes `[translation.deepseek]`; `runtime.rs` hardcodes `extra_settle_ms: 1000` and `provider: "deepseek"`.
- The cache key already includes `provider` and `model`; changing either clears both cache tiers in `Pipeline::settings_changed`.
- `reqwest` currently enables only `json`; streaming needs its byte stream.
- `overglot-core` does not depend on Tokio, so streaming must not force a Tokio type into the provider trait.

## Goals / Non-Goals

**Goals:**

- Make any OpenAI-compatible chat completions endpoint a first-class provider, with DeepSeek as a preset.
- Deliver streamed content to the pipeline and show it provisionally without marking the line ready.
- Let users disable the settle wait entirely and tune the growth wait, with a one-click instant-text preset.
- Preserve the existing cache, hygiene, failure-isolation, untrusted-text, and privacy contracts.

**Non-Goals:**

- Local CTranslate2 inference, LAN translation serving, model downloads, or model management.
- Prompt/context strategy changes or translation-quality tuning.
- Supporting non-chat completion APIs or non-OpenAI wire protocols.
- Changing the default settle values for existing users.
- Guaranteeing identical SSE behavior across every proxy; the parser follows the common OpenAI format and tolerates minor variations.

## Decisions

### 1. Generic client with provider presets, not a vendor adapter layer

Rename the provider surface to an OpenAI-compatible client:

- `DeepSeekClient` -> `OpenAiClient`
- `DeepSeekClientConfig` -> `OpenAiClientConfig`
- `DeepSeekTranslator` -> `OpenAiTranslator`
- `DeepSeekConfig` -> `OpenAiConfig`

`OpenAiClientConfig` gains `base_url`, `stream`, and optional provider-specific request fields. The request body contains only standard fields (`model`, `messages`, `temperature`, `max_tokens`, `stream`) plus explicitly configured extra fields. A `ProviderPreset` (`DeepSeek` or `Generic`) controls built-in behavior: `DeepSeek` adds `thinking: {"type": "disabled"}`, `Generic` adds nothing unless `extra_body` is configured.

Alternatives considered:

- Keep `DeepSeekClient` and wrap it: rejected because the name and config surface stay vendor-specific.
- Always send `thinking` disabled: rejected because generic endpoints may reject unknown fields.
- One trait implementation per vendor: unnecessary for this scope and would not help local OpenAI-compatible servers.

### 2. Configuration migration without a version bump

The persistent file gains `[translation.openai]`:

```toml
[translation]
max_in_flight = 3

[translation.openai]
preset = "deepseek"          # or "generic"
base_url = "https://api.deepseek.com"
model = "deepseek-flash"
api_key = "sk-..."           # optional
api_key_required = true
timeout_ms = 5000
context_lines = 3
min_context_chars = 20
stream = true
# extra_body = '{"thinking":{"type":"disabled"}}'
```

`RawConfig` accepts both `translation.openai` and legacy `translation.deepseek`. The loader prefers `openai`, falls back to `deepseek`, then defaults. Saving writes only `openai`. `CONFIG_VERSION` stays at 1 because the change is additive and old files remain readable.

Credential precedence:

1. `OVERGLOT_TRANSLATION_API_KEY`
2. `DEEPSEEK_API_KEY` (legacy fallback)
3. configured key

An empty key is allowed when `api_key_required = false`; no `Authorization` header is sent. When `api_key_required = true` and no key resolves, translation is disabled at startup with an actionable error. The Local preset sets `api_key_required = false`.

Cache identity:

- Built-in DeepSeek preset keeps `provider = "deepseek"` to preserve existing cache entries.
- Custom endpoints use `provider = "openai:<normalized-base-url>"`.
- A custom endpoint change therefore clears the cache through the existing provider comparison.

Alternatives considered:

- Bump `CONFIG_VERSION`: rejected because the loader rejects unknown versions instead of migrating them.
- Always use a new provider id: rejected because it throws away the existing DeepSeek cache for no user benefit.
- Use `OPENAI_API_KEY` automatically: rejected because it is commonly set for unrelated tools and would surprise users.

### 3. Streaming over standard SSE

When streaming is enabled, the client sends `stream: true` and parses the response as Server-Sent Events:

- Read the body as a byte stream.
- Buffer bytes into lines; accept `data: ...` lines, ignore comments/blank keep-alives.
- Stop on `data: [DONE]`.
- Extract `choices[0].delta.content`; ignore `reasoning_content` and role-only deltas.
- Surface an `error` object as a provider error.
- Treat a stream that ends without content as `EmptyOutput`.

Transport and dependency choice:

- Add `reqwest`'s `stream` feature and use its `bytes_stream`.
- Add `futures-util` for `StreamExt` (or an equivalent small helper).
- Use a manual parser rather than a full EventSource client: the OpenAI stream is line-oriented, and a manual parser avoids another dependency and lets us enforce the exact timeout behavior.

Timeout policy:

- The existing `timeout_ms` remains the total request deadline.
- First content must arrive within `min(2 s, timeout_ms)`.
- The gap between chunks must not exceed 2 seconds.
- Retries remain limited to 429/5xx before the stream starts. Once content has been delivered, a failure is final; retrying would duplicate text.

Alternatives considered:

- `eventsource-stream`: convenient but adds a dependency and a version-compatibility risk for a small line parser.
- WebSocket: not the OpenAI-compatible contract.
- Non-streaming only: rejected by the change's purpose.

### 4. Streaming plumbing without Tokio in `overglot-core`

Add a defaulted method to `Translator`:

```rust
async fn translate_stream(
    &self,
    request: &TranslationRequest,
    on_delta: &(dyn Fn(&str) + Send + Sync),
) -> Result<String, TranslationError> {
    self.translate(request).await
}
```

Non-streaming translators keep working and emit no partial updates. `OpenAiTranslator` overrides the method when streaming is configured and invokes `on_delta` for each content chunk.

`TranslationService` sends two event kinds through its existing `mpsc` channel:

- `Delta { tag, text, elapsed_ms }`
- `Finished { tag, result, duration_ms }`

The callback sends `Delta` directly; the task sends `Finished` after cleaning the final text. The channel is unbounded, so the callback never blocks the HTTP stream. Cancellation still uses `JoinHandle::abort`; dropping the future drops the response stream and the callback.

Alternatives considered:

- Return a `Stream` from the trait: more invasive, requires a futures dependency in `overglot-core`, and complicates cancellation.
- Put a Tokio channel in the trait: couples the domain crate to Tokio.
- Send every delta straight to the overlay: bypasses pipeline state and makes stale-revision handling impossible.

### 5. Partial text is pipeline state, not a ready translation

`Line` gains `partial: Option<String>`. The pipeline handles `TranslationDelta` only when the tag's generation, sequence, and revision still match an active pending line. It stores the text, updates diagnostics, and refreshes the panel at most every ~50 ms; the final result always refreshes immediately.

Rendering:

- Add `PanelEntry::provisional(text)` as `kind = Pending` and `placeholder = false`.
- Pending entries with partial text render the translation with the pending dim factor, independent of the placeholder mode.
- Pending entries without partial text keep the existing `PanelEntry::pending(source)` behavior.
- `fill_line` clears `partial`, sets `translation`, enters the context history, and marks the line ready.
- Partial text never enters `self.context`, the cache, or the ready/min-visible logic.

Failure behavior:

- A mid-stream failure keeps the last partial text as provisional, marks the line failed, and reports the error. It does not mark ready or cache.
- A failure with no partial text keeps the existing warning marker.

Diagnostics gain `translation_ttft_ms`, `translation_partial_updates`, and `translation_stream_failures`.

Alternatives considered:

- Reuse `translation` for partial text: makes ready-state checks ambiguous and risks caching partial text.
- Add a new `PanelEntryKind::Provisional`: a constructor over the existing `Pending` kind with `placeholder = false` achieves the same rendering without changing the public enum.
- Refresh on every delta: too many overlay IPC updates and redraws.

### 6. Settle becomes a configurable debounce

`overglot-settings::PipelineConfig` gains `growth_settle_ms` (default 1000, valid `0..=10_000`). The application pipeline config renames `extra_settle_ms` to `growth_settle_ms` and passes it through `runtime.rs`.

Behavior:

- `settle_ms = 0` already produces a deadline at `now`; the next `on_tick` confirms the line. No special-case branch is needed.
- `growth_settle_ms = 0` does the same for a growing line.
- The default remains 500/1000, so existing users keep the current pacing.
- The settings UI adds a growth-settle slider and an instant-text preset button that sets both values to zero.
- The UI label becomes "Задержка стабилизации текста" with the hint that zero translates immediately.

Alternatives considered:

- Add a `settle_mode` enum (`instant`/`balanced`/`custom`): extra persisted state for a two-value preset; a button is sufficient.
- Change the default to zero: would regress typewriter subtitles and surprise existing users.
- Start translation before confirmation: conflicts with the provisional-line contract and would increase wasted requests.

### 7. Settings UI structure

The Translation page keeps context and game-notes controls and replaces the DeepSeek card with a provider card:

- Preset selector: DeepSeek / Generic / Local.
- Base URL, model, optional API key, `api_key_required`.
- Streaming toggle.
- Advanced JSON field for `extra_body`.
- Inline validation for base URL and model.

Presets fill the fields and set `api_key_required` / `extra_body` appropriately. Editing the base URL away from the DeepSeek host switches the preset to Generic so the `thinking` field is not sent to a foreign endpoint. Existing auto-save and redaction behavior apply.

Pacing controls add "Задержка при дописывании" and the instant-text preset. The first-run checklist treats a credential-free local endpoint as complete; a remote preset without a key stays incomplete.

### 8. Failure and cache boundaries

- Only the final cleaned translation is cached; a partial stream never writes to either cache tier.
- A failed stream releases its concurrency slot and reports the error for that line; other requests continue.
- The cache key continues to include provider, model, languages, prompt, and game notes. The provider string carries the endpoint identity for custom servers.
- Changing the endpoint, model, stream setting, or credential reloads the translation service; endpoint/model changes also clear the cache. Toggling streaming alone does not change translation semantics and may keep the cache, but reloading the service is simpler and acceptable.

## Risks / Trade-offs

- **Partial text can flicker** -> Use provisional dimming, throttle to ~50 ms, always replace with the cleaned final, and allow `stream = false`.
- **Providers differ in SSE details** -> Parse the common `data:`/`[DONE]` format, tolerate missing `[DONE]` when content exists, and test with wiremock streams.
- **A generic endpoint receives an unexpected field** -> Default to standard fields; send `thinking` only for the DeepSeek preset; auto-switch preset on base-URL edits.
- **Optional keys hide a misconfiguration** -> `api_key_required` defaults true for remote presets; a 401 is surfaced with the provider body.
- **Cache identity changes** -> Keep the old `deepseek` id for the preset; custom endpoints get a new id and a one-time miss.
- **Settle 0 increases OCR revisions** -> Make it opt-in; the instant preset is explicit; diagnostics show revision/cancellation counts.
- **A slow stream occupies a slot** -> First-token and idle timeouts bound it; retries do not start after content.
- **Overlay IPC churn** -> Pipeline-side throttling and `PanelContent` equality checks suppress redundant frames.
- **Config migration changes the file shape** -> Old files remain readable; save rewrites the new section; document the change and test both paths.

## Migration Plan

1. Add the new config fields with defaults and legacy fallback; keep `CONFIG_VERSION = 1`.
2. Keep the default DeepSeek endpoint/model and the `deepseek` cache identity.
3. Default `translation.openai.stream` to `true`; users who dislike partial text can disable it without restarting after the setting is applied.
4. On upgrade, the first save rewrites `[translation.deepseek]` as `[translation.openai]`; the old section is no longer written.
5. Rollback is configuration-only: set `stream = false`, or restore the old file; cached final translations remain usable under the preserved DeepSeek identity.

## Open Questions

- Should the first-token/idle timeouts become user-facing settings later, or stay fixed derived defaults for this change?
- Should the instant-text preset be a persisted mode (shown as selected on reload) instead of a button that writes `0`/`0`?
