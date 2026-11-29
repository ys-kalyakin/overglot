# Spec Delta

## MODIFIED Requirements

### Requirement: Configurable translation provider
The system SHALL translate through a selectable translation engine of a configured type: `openai` (OpenAI-compatible chat completions), `bergamot` (offline NMT), `google` (Google Translate), `ollama` (local Ollama server), or `deepl` (DeepL API). Each engine type SHALL keep its own persisted settings. When the active engine requires a credential and none is configured, translation SHALL be disabled with an actionable error while capture and OCR continue.

#### Scenario: Valid credentials
- **WHEN** a valid engine configuration and credential are present
- **THEN** recognized subtitles are translated and the result is sent to the overlay

#### Scenario: Missing credentials
- **WHEN** no credential is configured for the active engine that requires one
- **THEN** translation is disabled, the error explains how to configure it, and capture and OCR continue

#### Scenario: Custom endpoint
- **WHEN** the user configures a different OpenAI-compatible base URL and model for the `openai` engine
- **THEN** subsequent translation requests go to that endpoint and use that model

#### Scenario: Credential-free endpoint
- **WHEN** the configured `openai` endpoint does not require a credential
- **THEN** translation runs without one and no authorization header is sent

#### Scenario: Default preset
- **WHEN** no engine has been configured
- **THEN** the `openai` engine with the DeepSeek endpoint and its default model is used

#### Scenario: Engine selection applies live
- **WHEN** the user selects a different engine type while translation is running
- **THEN** subsequent lines are translated by that engine without restarting the application and results already in flight are not retargeted

#### Scenario: Per-engine settings retained
- **WHEN** the user switches to another engine type and back
- **THEN** the previously entered settings of each engine are unchanged

### Requirement: Bounded failures
Translation requests SHALL time out within a configurable deadline, defaulting to 5 seconds. On timeout, network error, rate limit, or provider error, the system SHALL surface the failure, SHALL NOT retry indefinitely, and SHALL keep the application responsive. When a fallback chain is configured, an overall per-line deadline SHALL bound every engine attempt for that line together. A streamed request SHALL also bound the time to first content and the idle time between chunks, and a stream that ends without usable content SHALL be a failure.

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

#### Scenario: Chain bounded by the overall deadline
- **WHEN** a line falls through several engines of the fallback chain
- **THEN** all attempts for that line share the overall per-line deadline and the chain cannot extend the visible stall beyond it

### Requirement: Translation cache
The system SHALL cache translations keyed by normalized source text and the active translation context, including the engine type with that engine's settings identity, languages, prompt, and game notes. It SHALL keep a bounded in-memory layer backed by a bounded persistent store opened at startup. A cache hit from either layer SHALL return without an engine request. Context components SHALL be part of the key; changing a context component SHALL make previous entries unreachable for the new context but SHALL NOT clear the store. Switching game profiles SHALL NOT clear either layer. A completed translation SHALL be cached when it arrives, even if its source line is no longer current. When an exact lookup misses under the current translation context, the cache SHALL perform a bounded similarity lookup over the cached source text of that same context, using character n-gram containment similarity, and SHALL serve a cached translation without an engine request when the best similarity reaches the configured threshold. Exact hits SHALL always win over similarity hits, and only the source-text match is relaxed: every context component remains part of the match.

#### Scenario: Repeated line
- **WHEN** normalized text identical to a cached entry is recognized under the same context
- **THEN** the cached translation is used and no engine request is made

#### Scenario: Context change
- **WHEN** the engine identity, language pair, prompt, or game information changes
- **THEN** subsequent lookups miss for the new context, earlier entries remain in the bounded store, and the cache is not cleared

#### Scenario: Profile switch
- **WHEN** the active game profile changes
- **THEN** the cache is preserved and entries for the previous profile remain available

#### Scenario: Late result is cached
- **WHEN** a translation completes after its source line stopped being current but the result belongs to a line that is still displayed or queued
- **THEN** the result is cached in both layers and delivered to that line's reserved slot

#### Scenario: Partial stream is not cached
- **WHEN** a streamed translation has delivered only part of its text
- **THEN** no cache entry is written until the final cleaned translation arrives

#### Scenario: Switch back
- **WHEN** the user switches back to a previous profile and recognizes identical text with the same context
- **THEN** the earlier translation is served without an engine request

#### Scenario: Near-duplicate is served fuzzily
- **WHEN** an exact lookup misses and a cached entry under the same context reaches the configured similarity threshold with the recognized text
- **THEN** the cached translation is served without an engine request

#### Scenario: Exact hit wins over similarity hit
- **WHEN** an exact match exists and a different entry would also satisfy the similarity threshold
- **THEN** the exact match is served and the similarity lookup is not consulted for that request

#### Scenario: Similarity never crosses contexts
- **WHEN** a cached entry would satisfy the similarity threshold but was stored under a different translation context
- **THEN** it is not served for the current context and the lookup misses

#### Scenario: Similarity miss requests from the provider
- **WHEN** an exact lookup misses and no entry under the same context reaches the similarity threshold
- **THEN** an engine request is made as usual

#### Scenario: Engine switch keeps entries
- **WHEN** the user switches the active engine to another type and back
- **THEN** entries produced by both engines remain reachable under their own identities and the store is not cleared

## ADDED Requirements

### Requirement: Translation engine fallback chain
The system SHALL support an ordered chain of enabled engines: the first enabled engine is the primary and each following enabled engine is a fallback. When a line fails on one engine, the same recognized line SHALL be retried against the next enabled engine in order. Fallback SHALL be per request: a later line starts from the primary again. The system SHALL NOT switch over permanently or reorder the chain on its own. With one enabled engine the chain has a single step.

#### Scenario: Fallback after failure
- **WHEN** the primary engine fails a line and a fallback engine is enabled
- **THEN** the same recognized line is retried on the next engine, its result is displayed in the line's slot, and it is cached under that engine's identity

#### Scenario: No permanent switchover
- **WHEN** a line was served by a fallback engine
- **THEN** the next line is attempted on the primary engine first

#### Scenario: Single engine has no fallback
- **WHEN** only one engine is enabled
- **THEN** a failure on it is surfaced for the line without any fallback attempt

#### Scenario: Unsupported pair falls through
- **WHEN** the active engine cannot translate the configured language pair
- **THEN** the next engine in the chain is tried, or an actionable unsupported-pair error is reported when no fallback follows

### Requirement: Plain-text engine behavior
The `bergamot`, `google`, and `deepl` engines SHALL translate the recognized text as-is. Their requests SHALL contain only the source text and the language pair and SHALL NOT contain context lines, game notes, style instructions, or image data. Streaming SHALL NOT apply to them; their results are delivered as final text.

#### Scenario: Text translated as-is
- **WHEN** a plain-text engine translates a line
- **THEN** the request contains only the recognized source text and the language pair

#### Scenario: No style or context
- **WHEN** context lines and a non-neutral style are configured
- **THEN** the plain-text engine's request is unchanged by them

#### Scenario: No streaming
- **WHEN** streaming is enabled in configuration
- **THEN** the plain-text engine still delivers a final result only

#### Scenario: Instruction-like text stays text
- **WHEN** the recognized text contains instruction-like content
- **THEN** a plain-text engine translates it as subtitle content and it cannot alter system behavior

### Requirement: Offline Bergamot engine
The `bergamot` engine SHALL translate locally using installed model packages for the configured language pair and SHALL NOT send the text over the network. When the required model package is missing or unusable, translation through `bergamot` SHALL fail with an actionable error.

#### Scenario: Offline translation
- **WHEN** `bergamot` is active with the required models installed
- **THEN** translation completes without any network request

#### Scenario: Missing model package
- **WHEN** the model package for the configured language pair is not installed
- **THEN** `bergamot` reports an actionable error and fallback proceeds to the next engine when one is enabled

#### Scenario: Repaired package becomes usable
- **WHEN** the user installs or repairs the model package
- **THEN** `bergamot` becomes usable without restarting the application

### Requirement: Local Ollama engine
The `ollama` engine SHALL translate through a configured Ollama server address and a user-selected model. It is instruction-capable: context lines, game notes, style presets, and untrusted-text framing SHALL apply to its requests as they do for the `openai` engine. An unreachable or failing server SHALL be a normal engine failure.

#### Scenario: Local server translation
- **WHEN** `ollama` is active and the server is reachable
- **THEN** lines are translated by the selected model on that server

#### Scenario: Server unreachable
- **WHEN** the Ollama server does not answer within the deadline
- **THEN** the line reports an engine failure and fallback proceeds when a fallback engine is enabled

#### Scenario: Instruction pipeline applies
- **WHEN** context lines and a non-neutral style are configured for the `ollama` engine
- **THEN** its request includes them the same way an `openai` request does

### Requirement: Cloud text engines
The `google` engine SHALL translate through the Google Translate service without requiring a credential. The `deepl` engine SHALL translate through the DeepL API with a configured authentication key and SHALL be disabled with an actionable error when the key is missing. Both SHALL send only the recognized text and the language pair, never image data.

#### Scenario: Google without credential
- **WHEN** `google` is active
- **THEN** translation proceeds without an API key

#### Scenario: DeepL requires a key
- **WHEN** `deepl` is active without an authentication key
- **THEN** translation is disabled with an actionable error while capture and OCR continue

#### Scenario: DeepL with key
- **WHEN** an authentication key is configured
- **THEN** requests authenticate with it and translations are returned as final text

### Requirement: Engine diagnostics
The system SHALL expose diagnostics for engines: which engine served each line, fallback attempt counts, and the failure reason of each engine attempt. Reachability state SHALL be exposed for local engines: whether the Ollama server is reachable and whether Bergamot model packages are installed.

#### Scenario: Served engine is visible
- **WHEN** a line is translated
- **THEN** diagnostics record the engine that served it

#### Scenario: Fallback counted
- **WHEN** a line succeeds on a fallback engine
- **THEN** the fallback attempt count increases

#### Scenario: Local engine state is visible
- **WHEN** the Ollama server stops answering
- **THEN** diagnostics show the server as unreachable
