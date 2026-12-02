# Spec Delta

## ADDED Requirements

### Requirement: GigaChat translation engine

The translation pipeline SHALL support `gigachat` as a distinct engine type with its own persisted settings, the canonical endpoint `https://api.giga.chat/v1`, a dedicated GigaChat authorization key, and a required model. It SHALL be selectable in the fallback chain alongside `openai`, `ollama`, `deepl`, `google`, and `bergamot`. A missing authorization key or empty model SHALL disable GigaChat translation with an actionable error while capture and OCR continue and other engines remain usable.

#### Scenario: GigaChat engine selected

- **WHEN** GigaChat is active with a valid authorization key and model
- **THEN** translation requests go to the GigaChat chat-completions endpoint with that model

#### Scenario: GigaChat coexists with another engine

- **WHEN** the fallback chain contains both GigaChat and the OpenAI-compatible engine
- **THEN** each engine uses its own endpoint, credential, model, and settings

#### Scenario: Missing authorization key

- **WHEN** GigaChat is active and no GigaChat authorization key is configured
- **THEN** GigaChat translation is disabled with an actionable error while capture, OCR, and other engines continue

#### Scenario: Empty model

- **WHEN** the GigaChat model is empty
- **THEN** the configuration is rejected with an actionable error

### Requirement: GigaChat chat contract

GigaChat requests SHALL conform to the GigaChat chat-completions schema: a positive temperature, at most one system message placed first, the selected model, and standard chat messages. Requests SHALL NOT include provider-specific fields from other engines, such as the DeepSeek `thinking` field or a generic `extra_body`. The client SHALL parse GigaChat's non-streaming response and its SSE `delta.content`, `finish_reason`, and `[DONE]` sequence.

#### Scenario: Request accepted by GigaChat

- **WHEN** the GigaChat client sends a translation request
- **THEN** the request uses a positive temperature and contains no DeepSeek or generic-provider fields

#### Scenario: Single system message

- **WHEN** the translation prompt is built
- **THEN** it contains at most one system message and that message is first

#### Scenario: Streaming response

- **WHEN** GigaChat returns SSE content
- **THEN** the client accumulates `delta.content`, stops on the terminal finish, and returns the complete translation

### Requirement: GigaChat OAuth token lifecycle

The GigaChat client SHALL obtain an access token from the GigaChat OAuth endpoint using the configured authorization key and the personal scope, cache the token in memory, refresh it before expiry or after an unauthorized response, and never persist or log it. An OAuth failure SHALL be reported as a provider failure without an unbounded retry loop.

#### Scenario: Token acquired and reused

- **WHEN** multiple translation requests are made while the cached access token is valid
- **THEN** the requests reuse the cached token and do not repeat the OAuth exchange

#### Scenario: Token refreshed before expiry

- **WHEN** the cached access token is close to expiry
- **THEN** the next request obtains a new token before sending the chat request

#### Scenario: Unauthorized response refreshes once

- **WHEN** a chat request returns an unauthorized response despite a cached token
- **THEN** the client obtains a new token, retries the request once, and reports a provider failure if it still fails

#### Scenario: OAuth failure

- **WHEN** the OAuth endpoint rejects the authorization key or is unreachable
- **THEN** the request fails with an actionable provider error and no access token is persisted

### Requirement: GigaChat trust boundary

The GigaChat HTTP client SHALL trust the Russian Trusted Root CA required by the GigaChat endpoints. The additional trust SHALL be scoped to that client and SHALL NOT change trust for DeepSeek, generic, or other engines.

#### Scenario: GigaChat TLS succeeds

- **WHEN** the GigaChat client connects to the OAuth or chat endpoint
- **THEN** the connection validates against the bundled Russian trust root

#### Scenario: Other providers unaffected

- **WHEN** a DeepSeek or generic endpoint is used
- **THEN** its TLS trust configuration is unchanged by the GigaChat root

### Requirement: GigaChat model identity

The GigaChat cache identity SHALL include the selected model. Changing the model SHALL make previous entries unreachable under the new identity without clearing the cache store, and switching away from GigaChat SHALL preserve the GigaChat authorization key and model.

#### Scenario: Model change invalidates cache identity

- **WHEN** the user changes the GigaChat model
- **THEN** subsequent lookups use a new cache identity and earlier entries remain in the store

#### Scenario: Switching back preserves settings

- **WHEN** the user switches from GigaChat to another engine and back
- **THEN** the GigaChat authorization key and selected model are unchanged
