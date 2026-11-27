# Spec Delta

## MODIFIED Requirements

### Requirement: Configurable translation provider
The system SHALL translate through a configured OpenAI-compatible chat completions provider. It SHALL accept a configurable base URL, model, and optional API key, and SHALL offer DeepSeek as the default preset. When the endpoint requires a credential and none is configured, translation SHALL be disabled with an actionable error while capture and OCR continue. A credential-free endpoint SHALL be allowed.

#### Scenario: Valid credentials
- **WHEN** a valid provider configuration and credential are present
- **THEN** recognized subtitles are translated and the result is sent to the overlay

#### Scenario: Missing credentials
- **WHEN** no credential is configured for a remote endpoint that requires one
- **THEN** translation is disabled, the error explains how to configure it, and capture and OCR continue

#### Scenario: Custom endpoint
- **WHEN** the user configures a different OpenAI-compatible base URL and model
- **THEN** subsequent translation requests go to that endpoint and use that model

#### Scenario: Credential-free endpoint
- **WHEN** the endpoint does not require a credential
- **THEN** translation runs without one and no authorization header is sent

#### Scenario: Default preset
- **WHEN** no provider endpoint has been configured
- **THEN** the DeepSeek endpoint and its default model are used

### Requirement: Translation cache
The system SHALL cache translations keyed by normalized source text and the active translation context, including provider endpoint, model, languages, prompt, and game notes. It SHALL keep a bounded in-memory layer backed by a bounded persistent store loaded at startup. A cache hit from either layer SHALL return without a provider call. Changing any context component SHALL invalidate both layers. A completed translation SHALL be cached when it arrives, even if its source line is no longer current.

#### Scenario: Repeated line
- **WHEN** normalized text identical to a cached entry is recognized under the same context
- **THEN** the cached translation is used and no provider request is made

#### Scenario: Context change
- **WHEN** the provider endpoint, model, language pair, prompt, or game information changes
- **THEN** both the in-memory and persistent caches are cleared and subsequent lines are translated again

#### Scenario: Late result is cached
- **WHEN** a translation completes after its source line stopped being current but the result belongs to a line that is still displayed or queued
- **THEN** the result is cached in both layers and delivered to that line's reserved slot

#### Scenario: Partial stream is not cached
- **WHEN** a streamed translation has delivered only part of its text
- **THEN** no cache entry is written until the final cleaned translation arrives

### Requirement: Bounded failures
Translation requests SHALL time out within a configurable deadline, defaulting to 5 seconds. On timeout, network error, rate limit, or provider error, the system SHALL surface the failure, SHALL NOT retry indefinitely, and SHALL keep the application responsive. A streamed request SHALL also bound the time to first content and the idle time between chunks, and a stream that ends without usable content SHALL be a failure.

#### Scenario: Timeout
- **WHEN** the provider does not answer within the deadline
- **THEN** the request is abandoned, the failure is reported, and the next subtitle can still be translated

#### Scenario: Rate limited
- **WHEN** the provider returns a rate-limit or quota error
- **THEN** the system reports it and waits before a bounded retry instead of looping immediately

#### Scenario: Stream stalls
- **WHEN** a streamed response stops delivering content before the final result
- **THEN** the request is abandoned within the configured stream deadline and the failure is reported

#### Scenario: Empty stream
- **WHEN** a streamed response ends without any usable content
- **THEN** the system treats it as a failed translation and does not display a blank result

### Requirement: Translation output hygiene
The system SHALL present only the translated subtitle text in the overlay, stripping provider wrappers, code fences, quotes, or explanations. Empty or non-text output SHALL be treated as a failure. While a response is streaming, the overlay MAY show partial translated text, but the line SHALL NOT be marked ready and the partial text SHALL NOT be cached; the final cleaned translation SHALL replace it.

#### Scenario: Extra explanation
- **WHEN** the provider returns an explanation in addition to a translation
- **THEN** only the translated subtitle text is displayed

#### Scenario: Empty response
- **WHEN** the provider returns no usable translation
- **THEN** the system reports a failure and does not display a blank translation

#### Scenario: Partial text is provisional
- **WHEN** the first streamed text arrives before the response is complete
- **THEN** it is displayed as provisional text and the line is not yet marked ready

#### Scenario: Final text replaces partial
- **WHEN** the stream completes
- **THEN** the cleaned final translation replaces the partial text and the line becomes ready

## ADDED Requirements

### Requirement: Streamed translation delivery
The system SHALL request streamed completions when streaming is enabled and SHALL deliver partial translated text and the final result separately, tagged with the line's recognition sequence. Partial text SHALL NOT mark the line ready or enter the cache. The final result SHALL be cleaned and cached. A cancelled or broken stream SHALL stop delivery for that line without affecting other requests.

#### Scenario: Deltas are delivered
- **WHEN** the provider streams translation content
- **THEN** each update is delivered with its line's recognition sequence while the line remains pending

#### Scenario: Final result is delivered
- **WHEN** the provider finishes the streamed response
- **THEN** the final translation is cleaned, cached, and delivered as the line's ready result

#### Scenario: Line growth cancels the stream
- **WHEN** the source text of a streaming line grows
- **THEN** that stream is cancelled or disregarded and no partial or final text from it is displayed

#### Scenario: Broken stream is isolated
- **WHEN** one streamed request fails mid-response
- **THEN** that line reports a failure and other in-flight requests continue normally

#### Scenario: Streaming disabled
- **WHEN** streaming is disabled in configuration
- **THEN** the system requests a non-streamed completion and delivers only the final result

### Requirement: Provider-specific request options
The system SHALL send only standard OpenAI-compatible fields by default. It SHALL apply provider-specific request fields, such as DeepSeek's disabled thinking option, only when the active preset or configuration enables them. A generic endpoint SHALL NOT receive provider-specific fields it did not configure.

#### Scenario: DeepSeek preset
- **WHEN** the DeepSeek preset is active
- **THEN** the request includes its disabled-thinking option

#### Scenario: Generic endpoint
- **WHEN** a generic OpenAI-compatible endpoint is active without extra options
- **THEN** the request omits provider-specific fields such as disabled thinking

#### Scenario: Configured extra options
- **WHEN** the user configures additional request fields for the endpoint
- **THEN** those fields are included in the request body
