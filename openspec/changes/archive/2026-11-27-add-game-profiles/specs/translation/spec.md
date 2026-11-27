# Spec Delta

## MODIFIED Requirements

### Requirement: Translation cache
The system SHALL cache translations keyed by normalized source text and the active translation context, including provider endpoint, model, languages, prompt, and game notes. It SHALL keep a bounded in-memory layer backed by a bounded persistent store loaded at startup. A cache hit from either layer SHALL return without a provider call. Context components SHALL be part of the key; changing a context component SHALL make previous entries unreachable for the new context but SHALL NOT clear the store. Switching game profiles SHALL NOT clear either layer. A completed translation SHALL be cached when it arrives, even if its source line is no longer current.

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
