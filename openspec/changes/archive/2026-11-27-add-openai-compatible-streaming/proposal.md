# Proposal

## Why

Two avoidable waits dominate subtitle latency: the pipeline always waits out a settle window even when the game shows a complete line at once, and the overlay shows nothing until the provider returns the whole response. The provider is also hard-coded to DeepSeek, so users cannot point the app at another OpenAI-compatible endpoint or a local server. This change makes the wait configurable, displays streamed text as it arrives, and generalizes the provider.

## What Changes

- Allow `pipeline.settle_ms = 0` and make the growth/typewriter settle value configurable. Add an explicit "instant text" preset (`0`/`0`) and clearer UI labels. The default settle behavior stays unchanged.
- Add streamed chat completions (`stream: true`, SSE) with partial translations displayed while the line is still pending. Only the cleaned final translation is cached. First-token and total/idle timeouts stay bounded, overlay updates are throttled, and a broken stream does not mark a partial line as ready.
- Replace the DeepSeek-specific client, translator, config model, and settings labels with a generic OpenAI-compatible provider. `base_url`, `model`, and an optional API key become configurable; DeepSeek remains a built-in preset and the default.
- Make provider-specific request fields optional (for example DeepSeek's `thinking: disabled`) so generic endpoints do not receive unknown fields. Add an optional `extra_body`-style extension point.
- Include the endpoint identity in the translation cache key. A provider change clears both cache tiers; renaming the existing provider causes one expected cache miss unless the DeepSeek preset keeps its old identity.
- Keep existing configuration working: read legacy `[translation.deepseek]`, migrate it to `[translation.openai]` on save, and keep `DEEPSEEK_API_KEY` as a credential fallback while adding a generic environment variable.
- Extend the settings UI with provider presets, base URL, model, optional key, streaming toggle, settle/growth-settle controls, and inline help. First-run setup accepts a local endpoint that needs no credential.
- **BREAKING** (configuration surface): the documented `[translation.deepseek]` section becomes `[translation.openai]`. Existing files are read and migrated, so the break is limited to the file shape, not to user data.

Out of scope: the local CTranslate2 model itself, a LAN translation server, model download/management, and changes to translation quality or prompt strategy.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `translation`: generalizes the provider contract to any OpenAI-compatible chat completions endpoint, adds optional credentials and streamed responses, and defines provider identity for caching.
- `auto-translation-pipeline`: allows disabling the settle wait, makes the growth settle value configurable, and defines how partial streamed translations are displayed and finalized.
- `app-settings`: adds provider endpoint/model/key/streaming controls, settle controls, configuration migration, and an optional-credential first-run path.

## Impact

- **Affected code:** `overglot-translation` (client, translator, prompt/request body, cache identity, tests), `overglot-app` (runtime loading, translation service, pipeline state/actions, diagnostics, settings UI), `overglot-settings` (configuration schema, validation, migration), and documentation under `docs/`.
- **Configuration:** new `[translation.openai]` section, `translation.openai.stream`, and `pipeline.growth_settle_ms`; legacy `[translation.deepseek]` remains readable.
- **Dependencies:** SSE parsing either manually over a byte stream or through a small streaming/eventsource crate; no new runtime platform.
- **Behavior:** streamed partial text may appear before the final translation; a zero settle translates on the next pipeline tick; a custom endpoint can run without an API key.
- **Unchanged:** prompt content and context rules, untrusted-text boundary, output hygiene, cache bounds and persistence, capture/OCR/overlay backends, and the default DeepSeek endpoint/model.
