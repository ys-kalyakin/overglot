# Spec Delta

## MODIFIED Requirements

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

## ADDED Requirements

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
