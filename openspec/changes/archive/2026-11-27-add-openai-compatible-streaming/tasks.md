# Tasks

## 1. Configuration and compatibility

- [x] 1.1 Replace `DeepSeekConfig` with `OpenAiConfig` in `overglot-settings` (`preset`, `base_url`, `model`, `api_key`, `api_key_required`, `stream`, `timeout_ms`, `context_lines`, `min_context_chars`, optional `extra_body`) and add `pipeline.growth_settle_ms` with defaults; verify with `cargo test -p overglot-settings` covering defaults and ranges.
- [x] 1.2 Add raw parsing for `[translation.openai]` with a legacy `[translation.deepseek]` fallback and save-side migration; verify a legacy config round-trips, keeps its values, and is written as `[translation.openai]` in a unit test.
- [x] 1.3 Add generic credential resolution (`OVERGLOT_TRANSLATION_API_KEY`, then `DEEPSEEK_API_KEY`, then configured key) and honor `api_key_required`; verify precedence and empty-key behavior in `overglot-settings` and `overglot-translation` tests.
- [x] 1.4 Validate base URL, model, timeout, and settle ranges with field-specific errors and defaults; verify invalid values are reported and replaced without failing startup.
- [x] 1.5 Update the configuration examples and migration notes in `docs/translation.md` and `README.md`; verify the documented file parses and the legacy example still loads.

## 2. OpenAI-compatible client and streaming

- [x] 2.1 Rename the client/translator surface to `OpenAiClient`, `OpenAiClientConfig`, and `OpenAiTranslator`, send only standard chat-completions fields by default, and send DeepSeek's disabled-thinking option only for the DeepSeek preset; verify with wiremock assertions on the request path, authorization header, and body.
- [x] 2.2 Allow a credential-free endpoint by omitting the authorization header and support a custom `base_url`; verify with a mock server on a non-DeepSeek path and with no key configured.
- [x] 2.3 Add `reqwest` streaming support and a manual SSE parser for `data:` lines, comments, `[DONE]`, `delta.content`, and streamed error objects; verify parser tests cover normal chunks, keep-alives, missing `[DONE]`, malformed JSON, and an error event.
- [x] 2.4 Bound the stream with total, first-token, and idle timeouts, and keep retries limited to 429/5xx before content; verify stalled and empty streams fail without retrying after content.
- [x] 2.5 Add `Translator::translate_stream` with a non-streaming default and an `OpenAiTranslator` override that invokes the delta callback; verify a fake non-streaming translator emits only the final result and the OpenAI translator emits ordered deltas.
- [x] 2.6 Extend `TranslationService` with `Delta` and `Finished` events, forward deltas to the caller, and keep cancellation/concurrency behavior; verify concurrent, out-of-order, aborted, and mid-stream-failure tests.
- [x] 2.7 Document the provider contract, streaming behavior, timeouts, and local-endpoint example in `docs/translation.md`; verify the documented curl/TOML examples against a mock or local endpoint.

## 3. Pipeline streaming and settle controls

- [x] 3.1 Add `PanelEntry::provisional` and render provisional text with the pending dim factor regardless of placeholder mode; verify overlay layout tests cover partial text with `source`, `dots`, and `none` placeholders.
- [x] 3.2 Add `Line.partial`, a translation-delta pipeline event, stale tag/generation/revision filtering, and panel-refresh throttling; verify pipeline unit tests for accepted deltas, ignored stale deltas, and bounded refresh behavior.
- [x] 3.3 Finalize streamed lines by replacing the partial, cleaning the final text, caching it, and entering it into dialogue context; verify tests that partial text is never cached or treated as ready.
- [x] 3.4 Keep the last partial text visible on a mid-stream failure while marking the line failed and reporting the error; verify tests for failure with and without partial content.
- [x] 3.5 Rename `extra_settle_ms` to `growth_settle_ms`, pass it from settings/runtime, and support `0` for both settle values; verify tests for instant confirmation and instant growth with no extra wait.
- [x] 3.6 Add diagnostics for time to first streamed token, partial updates, stream completion, and stream failures; verify diagnostics tests and a log sample.
- [x] 3.7 Update `docs/pipeline.md` and `docs/performance.md` for partial display, settle 0, and streaming timing; verify the documented behavior matches the pipeline tests and record measurements after live verification.

## 4. Settings UI and first run

- [x] 4.1 Replace the DeepSeek provider card with preset, base URL, model, optional key, `api_key_required`, streaming toggle, and advanced `extra_body` controls; verify valid edits auto-save and invalid URL/model values show inline errors while the persisted value remains.
- [x] 4.2 Add growth-settle control, the instant-text preset, and clearer settle labels/help; verify changing the values updates the running pipeline without a restart.
- [x] 4.3 Adjust first-run completion so a credential-free local endpoint completes the credential step and a remote endpoint without a required key stays incomplete; verify setup-fact tests for both paths.
- [x] 4.4 Keep credential masking and redaction for the new provider fields; verify no key appears in diagnostics, logs, or the settings display.
- [x] 4.5 Update `docs/settings.md`, `docs/usage.md`, and `README.md` for provider presets, local endpoints, streaming, and instant-text controls; verify the documented flows match the UI and config keys.

## 5. Integration verification

- [x] 5.1 Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`; fix regressions and record the results.
- [x] 5.2 Exercise a mock OpenAI-compatible server end to end: custom base URL, streamed deltas, final replacement, cache write, and a cancelled stream; verify the test asserts the overlay receives provisional and final states.
- [x] 5.3 Verify against the real DeepSeek endpoint (ignored test or manual run) that custom configuration, streaming, and the legacy environment fallback still work; record time-to-first-token and total latency in `docs/performance.md`.
- [x] 5.4 Run `openspec validate add-openai-compatible-streaming --type change` and confirm the change remains valid after implementation.

## Workflow follow-up

- Review the proposal, delta specs, design, and tasks with the user before implementation.
- Start implementation only through a new `openspec-apply-change` request.
- Archive the change after the review and verification requirements are satisfied.
