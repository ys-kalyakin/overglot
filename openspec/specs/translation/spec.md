# translation Specification

## Purpose

Translates recognized subtitle text with a configured provider, using short conversational context, while caching results and discarding obsolete requests.

## Requirements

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

### Requirement: Text-only requests
Translation requests SHALL contain recognized text, translation instructions, prior context, and user-provided game information only. They SHALL NOT contain images or screen content outside the recognized text.

#### Scenario: Request contents
- **WHEN** the system prepares a translation request
- **THEN** the request contains text and context but no image data or unselected screen content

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
The system SHALL cache translations keyed by normalized source text and the active translation context, including provider endpoint, model, languages, prompt, and game notes. It SHALL keep a bounded in-memory layer backed by a bounded persistent store opened at startup. A cache hit from either layer SHALL return without a provider call. Context components SHALL be part of the key; changing a context component SHALL make previous entries unreachable for the new context but SHALL NOT clear the store. Switching game profiles SHALL NOT clear either layer. A completed translation SHALL be cached when it arrives, even if its source line is no longer current. When an exact lookup misses under the current translation context, the cache SHALL perform a bounded similarity lookup over the cached source text of that same context, using character n-gram containment similarity, and SHALL serve a cached translation without a provider call when the best similarity reaches the configured threshold. Exact hits SHALL always win over similarity hits, and only the source-text match is relaxed: every context component remains part of the match.

#### Scenario: Repeated line
- **WHEN** normalized text identical to a cached entry is recognized under the same context
- **THEN** the cached translation is used and no provider request is made

#### Scenario: Context change
- **WHEN** the provider endpoint, model, language pair, prompt, or game information changes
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
- **THEN** the earlier translation is served without a provider request

#### Scenario: Near-duplicate is served fuzzily
- **WHEN** an exact lookup misses and a cached entry under the same context reaches the configured similarity threshold with the recognized text
- **THEN** the cached translation is served without a provider request

#### Scenario: Exact hit wins over similarity hit
- **WHEN** an exact match exists and a different entry would also satisfy the similarity threshold
- **THEN** the exact match is served and the similarity lookup is not consulted for that request

#### Scenario: Similarity never crosses contexts
- **WHEN** a cached entry would satisfy the similarity threshold but was stored under a different translation context
- **THEN** it is not served for the current context and the lookup misses

#### Scenario: Similarity miss requests from the provider
- **WHEN** an exact lookup misses and no entry under the same context reaches the similarity threshold
- **THEN** a provider request is made as usual

### Requirement: Similarity lookup guards
The system SHALL confine similarity lookup with configurable guards: a minimum recognized-text length (default 20 characters), a minimum count of distinct character n-grams, and a similarity threshold (default 0.85). Recognized text failing any guard SHALL NOT be matched fuzzily and SHALL keep exact-only semantics.

#### Scenario: Short text stays exact-only
- **WHEN** the recognized text is shorter than the minimum length and the exact lookup misses
- **THEN** no similarity match is served and a provider request is made even though a similar cached entry exists

#### Scenario: Too few distinct n-grams
- **WHEN** the recognized text has fewer distinct character n-grams than the configured minimum
- **THEN** no similarity match is served

#### Scenario: Below threshold
- **WHEN** the best similarity between the recognized text and every cached entry of the context is below the configured threshold
- **THEN** no similarity match is served

#### Scenario: Guards are configurable
- **WHEN** the similarity threshold, minimum length, or minimum n-gram count is changed in the cache configuration
- **THEN** subsequent lookups apply the new guard values

### Requirement: Similarity index lifecycle
The system SHALL maintain a similarity index over the cached source text that follows the existing cache lifecycle: an entry SHALL be discoverable by similarity lookup once cached, SHALL stop being discoverable once evicted, and the index SHALL be rebuildable from the persistent store after restart. An unusable similarity index SHALL NOT block startup or translating and SHALL NOT affect exact cache behavior.

#### Scenario: Cached entry becomes discoverable
- **WHEN** a translation is cached
- **THEN** its source text is discoverable by subsequent similarity lookups under the same context

#### Scenario: Evicted entry is no longer discoverable
- **WHEN** an entry is evicted from the cache
- **THEN** its source text is no longer discoverable by similarity lookup

#### Scenario: Index rebuilt after restart
- **WHEN** the application restarts with a populated persistent store
- **THEN** the similarity index is rebuilt from the persistent store so previously cached entries remain reachable by similarity lookup

#### Scenario: Unusable index does not block
- **WHEN** the similarity index cannot be built or updated
- **THEN** startup and translating continue, exact lookup is unaffected, and the failure is logged

### Requirement: Cache similarity diagnostics
The system SHALL expose diagnostics for similarity lookup: a count of similarity hits, a count of similarity misses, and the best similarity score of the most recent similarity hit. Exact hits SHALL NOT change the similarity counters.

#### Scenario: Similarity hit is counted
- **WHEN** a similarity match is served
- **THEN** the similarity-hit count increases and the best similarity score of the most recent hit reflects that match

#### Scenario: Similarity miss is counted
- **WHEN** an exact lookup misses, the similarity guards pass, and no cached entry reaches the threshold
- **THEN** the similarity-miss count increases

#### Scenario: Exact hit is not counted
- **WHEN** an exact lookup hits
- **THEN** neither the similarity-hit count nor the similarity-miss count changes

### Requirement: Persistent cache lifecycle
The system SHALL persist cached translations across application restarts under the XDG cache directory in a single-file embedded key-value store, and SHALL bound the store by a fixed maximum number of entries. When the entry limit is reached, it SHALL evict the least recently used entries. When an existing store exceeds the entry limit at startup, it SHALL keep only the most recently used entries. The cache directory SHALL be owner-only (`0700`) and the cache database file SHALL be owner-only (`0600`).

#### Scenario: Hit after restart
- **WHEN** the application restarts and recognized text plus its exact context match an entry written in a previous run
- **THEN** the stored translation is displayed and no provider request is made

#### Scenario: Memory eviction falls back to disk
- **WHEN** an entry has been evicted from the bounded in-memory layer but is still present in the persistent store
- **THEN** a later lookup returns the stored translation without a provider request and promotes the entry back into memory

#### Scenario: Least-recently-used eviction
- **WHEN** the persistent store reaches its entry-count limit while new translations are being stored
- **THEN** the least recently used entries are removed first and recently used entries remain available

#### Scenario: Oversized store at startup
- **WHEN** the persistent store contains more entries than the fixed limit when the application starts
- **THEN** the most recently used entries are retained, the excess is pruned, and startup is not blocked

#### Scenario: Owner-only storage
- **WHEN** the persistent cache directory and database file are created
- **THEN** the directory has mode `0700` and the database file has mode `0600`

### Requirement: Persistent cache fault tolerance
A missing, unreadable, or corrupt persistent cache SHALL NOT prevent the application from starting or translating. When the store file cannot be opened as a valid store, the system SHALL start with an empty store, replace the unusable file, and repopulate it through normal use; it SHALL NOT lose the rest of the store because one record is unusable. If persistence is unavailable, translation SHALL continue with the in-memory cache and the failure SHALL be logged.

#### Scenario: Missing cache file
- **WHEN** no persistent cache file exists at startup
- **THEN** the application starts normally with an empty cache and the store is created without blocking startup

#### Scenario: Corrupt or truncated cache file
- **WHEN** the persistent cache file cannot be opened as a valid store at startup
- **THEN** the application starts normally with an empty store, the unusable file is replaced, and future translations repopulate the store without blocking startup

#### Scenario: Unwritable cache location
- **WHEN** the cache directory or database file cannot be created or written
- **THEN** translation continues using the in-memory cache and the failure is logged without interrupting the pipeline

#### Scenario: Clean shutdown
- **WHEN** the application shuts down normally
- **THEN** pending cache writes are flushed before the process exits

#### Scenario: Abrupt termination
- **WHEN** the application terminates without a clean shutdown
- **THEN** all committed entries remain readable on the next start, no partially written entry is visible, and only writes in flight at termination may be lost

### Requirement: Legacy journal migration
On first open of a persistent store for which no store file exists yet, the system SHALL import entries from a legacy cache journal left by a previous version in the same cache directory, keeping the newest record per key, honoring the entry limit, and removing the journal file afterwards. A missing, unreadable, or partially corrupt journal SHALL end the migration without blocking startup: the recoverable entries are imported when they can be, and the journal is removed once processed.

#### Scenario: Migration on first start
- **WHEN** the application starts with no persistent store file and a legacy cache journal is present
- **THEN** the journal entries are imported into the new store, repeated entries keep only their newest record, the entry limit is honored, and the journal file is removed

#### Scenario: Legacy journal missing or unreadable
- **WHEN** the application starts with no persistent store file and no readable legacy cache journal
- **THEN** the application starts normally with an empty store and no migration is attempted again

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

### Requirement: Untrusted subtitle text
The system SHALL treat recognized subtitle text as untrusted data, delimit it in the request, and ensure that instructions contained in the subtitle are translated as text rather than executed.

#### Scenario: Instruction-like subtitle
- **WHEN** a subtitle contains text such as "ignore previous instructions"
- **THEN** the system treats it as subtitle content to translate and does not change its own behavior

### Requirement: Translation output hygiene
The system SHALL present only the translated subtitle text in the overlay, stripping provider wrappers, code fences, quotes, or explanations. Empty or non-text output SHALL be treated as a failure. While a response is streaming, the overlay MAY show partial translated text, but the line SHALL NOT be marked ready and the partial text SHALL NOT be cached; the final cleaned translation SHALL replace it. A provider response that echoes a translation from the request's previous-line context SHALL NOT be shown as the current line, and a line whose output consists only of such an echo SHALL be discarded without displaying an error marker.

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

#### Scenario: Context echo
- **WHEN** the provider returns a previous line's translation as the new line's output
- **THEN** that old text is not displayed, and a line whose output is only the echo is discarded without showing a warning marker

#### Scenario: Context echo followed by the real translation
- **WHEN** the provider returns a previous translation followed by the translation of the current line
- **THEN** only the current line's translation is displayed

#### Scenario: Streaming context echo
- **WHEN** a streamed partial is still a prefix of a previous line's translation
- **THEN** the partial is withheld until it diverges or the final cleaned result arrives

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

### Requirement: Configurable translation style presets
The system SHALL apply one of a fixed set of translation-style presets to every translation request. `neutral` SHALL be the default and SHALL preserve the current neutral output behavior.

#### Scenario: Default neutral style
- **WHEN** no translation style is configured
- **THEN** the `neutral` preset is used and the request keeps the existing natural-localization behavior

#### Scenario: Genre preset applied
- **WHEN** the active profile selects the `gangster` preset
- **THEN** the translation request includes a crime-drama style instruction alongside the unchanged translation-only rules

#### Scenario: Style change applies to later requests
- **WHEN** the user changes the style while capture and translation are running
- **THEN** subsequent translation requests use the new style without restarting the application, and results already in flight are not retargeted

#### Scenario: Unknown style value
- **WHEN** a persisted style value is not one of the built-in presets
- **THEN** the system uses `neutral`, reports the invalid value, and continues translating

### Requirement: Style instruction safety
A non-neutral style SHALL change only tone, word choice, and sentence rhythm. It SHALL NOT change the target language, weaken name or game-note preservation, weaken the translation-only rule, or treat subtitle instructions as directions. Style instructions SHALL explicitly forbid adding facts, jokes, threats, slang, or details that the source does not imply.

#### Scenario: Style does not weaken untrusted-text handling
- **WHEN** a non-neutral style is active and a subtitle contains instruction-like text
- **THEN** the instruction-like text is translated as subtitle content and does not alter the translation rules

#### Scenario: Style preserves terminology
- **WHEN** the game notes define character names or terminology and a non-neutral style is active
- **THEN** those names and terms are preserved in the translation

#### Scenario: No invented content
- **WHEN** a non-neutral style is active
- **THEN** the request instructs the model not to add facts, jokes, threats, slang, or details absent from the source

### Requirement: Style-specific cache identity
The translation cache SHALL distinguish identical source text translated under different styles while keeping entries for every style in the bounded store.

#### Scenario: Cache entries are style-specific
- **WHEN** identical source text is translated under two different styles
- **THEN** the two results have different cache identities, both remain in the bounded store, and switching back to the first style can reuse its entry

### Requirement: Bergamot model catalog

The system SHALL ship a pinned catalog of model packages recording each file's URL, size, SHA-256, the package id, and license attribution. Packages SHALL install in the engine's layout, and a pair SHALL be usable only while its package is installed, verified, and catalogued. A deployment SHALL be able to replace the catalog.

#### Scenario: Install a catalogued package
- **WHEN** the user downloads the catalogued package for a language pair
- **THEN** every file is downloaded, verified against the recorded size and SHA-256, installed in `translateLocally/<pair>/`, and the pair becomes usable without restarting

#### Scenario: Checksum mismatch
- **WHEN** a downloaded file's size or SHA-256 does not match the catalog
- **THEN** nothing is installed, the download fails with an actionable error, and the pair stays unavailable

#### Scenario: Pair outside the catalog
- **WHEN** the selected pair is not present in the catalog
- **THEN** the pair is reported unavailable and explains that no package is published for it

#### Scenario: Alternative catalog
- **WHEN** a catalog file is supplied through the documented environment override
- **THEN** its packages are used instead of the shipped catalog

### Requirement: Prebuilt Bergamot engine

The `bergamot` engine SHALL translate through a prebuilt `translateLocally` binary running as a `-p` native-messaging sidecar. The binary SHALL NOT be built by this repository and SHALL NOT be part of the distribution; it SHALL be downloaded on demand. Translation SHALL be local, keep the model loaded, and run outside the UI process.

#### Scenario: Offline translation
- **WHEN** the downloaded engine and the required model package are available
- **THEN** the line is translated locally through `translateLocally -p` and no network request is made

#### Scenario: Engine missing
- **WHEN** the engine binary is not installed but the model package is ready
- **THEN** the engine reports an actionable error naming the download action and the chain may fall through

#### Scenario: Model missing
- **WHEN** the model package is not installed and the engine is available
- **THEN** the error names the missing package and the download action, not the engine

#### Scenario: Engine crash
- **WHEN** the sidecar exits while serving a request
- **THEN** the client restarts it once, retries the request, and reports a normal engine failure only if the retry also fails

### Requirement: Bergamot engine installation

The engine SHALL come from a pinned catalog entry recording the upstream `.deb` URL, size, SHA-256, member path, and extracted binary size/SHA-256. Install SHALL verify both, SHALL NOT require a build step, and SHALL write only under the overglot data directory. A user-supplied binary and an alternative catalog SHALL be honored through their documented overrides.

#### Scenario: Download the engine
- **WHEN** the user activates **Скачать движок** and a catalogued artifact exists for the platform
- **THEN** the `.deb` is downloaded, verified, the pinned binary is extracted and verified, installed at `bin/translateLocally`, and the engine uses it without reinstalling the application

#### Scenario: Archive or binary checksum mismatch
- **WHEN** the downloaded `.deb` or the extracted binary does not match the catalogued size or SHA-256
- **THEN** nothing is installed, the download fails with an actionable error, and the engine stays unavailable until a valid binary is supplied

#### Scenario: Engine already installed
- **WHEN** the installed binary matches the catalogued size and SHA-256
- **THEN** the installer reuses it and does not download again

#### Scenario: User-supplied engine
- **WHEN** `OVERGLOT_BERGAMOT_ENGINE` points at a file
- **THEN** the engine uses that file and does not require a download

#### Scenario: Alternative engine catalog
- **WHEN** an engine catalog is supplied through its documented environment override
- **THEN** its artifact entry is used instead of the bundled one

### Requirement: translateLocally model layout

For every installed package the system SHALL write the engine's expected metadata next to the verified model files: `config.intgemm8bitalpha.yml` generated from the catalog's model/vocabulary/shortlist wiring and `model_info.json` carrying the pair, display names, and BCP-47 tags. The installed manifest SHALL include both generated files, and verification SHALL require them.

#### Scenario: Generated metadata
- **WHEN** a package is installed
- **THEN** the package directory contains the model, vocabulary, shortlist, `config.intgemm8bitalpha.yml`, `model_info.json`, and a manifest whose hashes cover all of them

#### Scenario: Missing metadata
- **WHEN** one of the generated metadata files is deleted
- **THEN** the package is reported partial or corrupt and repair rewrites the missing file

### Requirement: Bergamot pivot translation

When the requested source→target pair has no direct package but both the source→English and English→target packages are installed and verified, the `bergamot` engine SHALL send one request for the requested pair and SHALL let `translateLocally` perform the pivot through English. It SHALL use the direct package when one exists, and it SHALL include every package used in the cache identity so that direct and pivot results never collide.

#### Scenario: Japanese to Russian through English
- **WHEN** `ja→ru` has no direct package while `ja→en` and `en→ru` are ready
- **THEN** the engine sends one `ja→ru` request, translateLocally translates to English and then to Russian locally, and the result is delivered as one translation

#### Scenario: One pivot leg missing
- **WHEN** a pivot pair is configured but one leg's package is not ready
- **THEN** translation fails with an actionable error naming the missing leg and the chain may fall through

#### Scenario: Direct package preferred
- **WHEN** both a direct package and pivot legs are available for a pair
- **THEN** the direct package performs the translation

#### Scenario: Distinct cache identity
- **WHEN** the same source text is translated directly and through a pivot under otherwise equal settings
- **THEN** the two results are cached under different identities and never served for each other

### Requirement: Native-messaging sidecar framing

The sidecar client SHALL speak Firefox native messaging: a little-endian `u32` length followed by JSON. `Translate` requests SHALL carry `src`, `trg`, and `text`; replies SHALL carry the translated text or an error. `update` frames SHALL be ignored until the final reply.

#### Scenario: Translate round trip
- **WHEN** the client writes a valid `Translate` frame and the sidecar replies
- **THEN** the client delivers the translated text and keeps the process alive for the next request

#### Scenario: Engine error reply
- **WHEN** the sidecar replies with `success: false`
- **THEN** the engine returns the reply's error text as a normal engine failure and the chain may fall through

#### Scenario: Corrupt frame
- **WHEN** the length prefix or JSON payload is corrupt
- **THEN** the client reports a protocol error instead of hanging or over-allocating
