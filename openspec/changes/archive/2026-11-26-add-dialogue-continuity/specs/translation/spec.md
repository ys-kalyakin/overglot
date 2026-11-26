# Spec Delta

## MODIFIED Requirements

### Requirement: Context-aware translation
The system SHALL include up to the configured number of previous subtitle lines and the configured game information in each translation request. It SHALL exclude context lines shorter than the configured minimum length, defaulting to 20 characters, and SHALL request translation into the configured target language. When requests run concurrently, a request MAY omit preceding lines whose translations are still pending.

#### Scenario: Conversational context
- **WHEN** previous subtitle lines meet the minimum length and their translations are available
- **THEN** up to the configured number of them are included in the request

#### Scenario: Short labels excluded
- **WHEN** a previous line is shorter than the minimum context length
- **THEN** it is omitted from the context

#### Scenario: Target language
- **WHEN** the target language is Russian
- **THEN** the translation is requested and displayed in Russian

#### Scenario: Concurrent request context
- **WHEN** a line is requested while the immediately previous lines are still waiting for their translations
- **THEN** the request uses the available completed context and does not wait for the pending lines

### Requirement: Translation cache
The system SHALL cache translations in memory keyed by normalized source text and the active translation context, including provider, model, languages, prompt, and game information. A cache hit SHALL be returned without a provider request. Changing any context component SHALL invalidate the cache. A completed translation SHALL be cached when it arrives, even if its source line is no longer the current line.

#### Scenario: Repeated line
- **WHEN** normalized text identical to a cached entry is recognized under the same context
- **THEN** the cached translation is used and no provider request is made

#### Scenario: Context change
- **WHEN** the provider, model, language pair, prompt, or game information changes
- **THEN** the cache is cleared and subsequent lines are translated again

#### Scenario: Late result is cached
- **WHEN** a translation completes after its source line stopped being current but the result belongs to a line that is still displayed or queued
- **THEN** the result is cached and delivered to that line's reserved slot

### Requirement: Obsolete request handling
When a different subtitle line becomes current, the system SHALL allow the in-flight translation to complete, cache its result, and deliver it to that line's reserved slot. It SHALL cancel or disregard a request only when the source text of the same line grows, or on pause, shutdown, or configuration reset.

#### Scenario: Rapid line change
- **WHEN** line A is being translated and line B becomes the current subtitle
- **THEN** line A's request completes, is cached, and is displayed in line A's slot while B is translated independently

#### Scenario: Same-line growth
- **WHEN** the source text of the line being translated grows before the response arrives
- **THEN** the obsolete request is cancelled or disregarded and the completed text is translated once

#### Scenario: Late result for a queued line
- **WHEN** a result arrives for a line whose source is no longer on screen but whose slot is still reserved
- **THEN** the result is accepted and displayed in that slot

#### Scenario: Pause
- **WHEN** the user pauses translation
- **THEN** all in-flight requests are cancelled and their results are discarded

## ADDED Requirements

### Requirement: Concurrent translation requests
The translation service SHALL support up to a configured number of concurrent provider requests, each tagged with the source line's recognition sequence. It SHALL deliver results individually, SHALL accept out-of-order completion, and SHALL NOT let one failed request cancel or block the others.

#### Scenario: Two requests in flight
- **WHEN** two recognized lines are waiting for translation and the configured limit is at least two
- **THEN** both requests are sent without waiting for the first to finish

#### Scenario: Concurrency limit
- **WHEN** the configured number of requests is already in flight
- **THEN** the next line waits and starts when a request slot becomes free

#### Scenario: Out-of-order delivery
- **WHEN** a later request completes before an earlier request
- **THEN** both results are delivered with their sequence tags and the caller can place them in the correct slots

#### Scenario: Isolated failure
- **WHEN** one concurrent request fails
- **THEN** the failure is reported for that line and the other in-flight requests continue normally

#### Scenario: Concurrency configuration
- **WHEN** the user changes the maximum number of concurrent requests
- **THEN** the new limit applies without restarting the application and never exceeds the configured bound
