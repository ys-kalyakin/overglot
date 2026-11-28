# Spec Delta

## MODIFIED Requirements

### Requirement: Translation cache
The system SHALL cache translations keyed by normalized source text and the active translation context, including provider endpoint, model, languages, prompt, and game notes. It SHALL keep a bounded in-memory layer backed by a bounded persistent store opened at startup. A cache hit from either layer SHALL return without a provider call. Context components SHALL be part of the key; changing a context component SHALL make previous entries unreachable for the new context but SHALL NOT clear the store. Switching game profiles SHALL NOT clear either layer. A completed translation SHALL be cached when it arrives, even if its source line is no longer current.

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

## ADDED Requirements

### Requirement: Legacy journal migration
On first open of a persistent store for which no store file exists yet, the system SHALL import entries from a legacy cache journal left by a previous version in the same cache directory, keeping the newest record per key, honoring the entry limit, and removing the journal file afterwards. A missing, unreadable, or partially corrupt journal SHALL end the migration without blocking startup: the recoverable entries are imported when they can be, and the journal is removed once processed.

#### Scenario: Migration on first start
- **WHEN** the application starts with no persistent store file and a legacy cache journal is present
- **THEN** the journal entries are imported into the new store, repeated entries keep only their newest record, the entry limit is honored, and the journal file is removed

#### Scenario: Legacy journal missing or unreadable
- **WHEN** the application starts with no persistent store file and no readable legacy cache journal
- **THEN** the application starts normally with an empty store and no migration is attempted again
