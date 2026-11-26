# Spec Delta

## MODIFIED Requirements

### Requirement: Translation cache
The system SHALL cache translations keyed by normalized source text and the active translation context, including provider, model, languages, prompt, and game notes. It SHALL keep a bounded in-memory layer backed by a bounded persistent store loaded at startup. A cache hit from either layer SHALL return without a provider call. Changing any context component SHALL invalidate both layers. A completed translation SHALL be cached when it arrives, even if its source line is no longer current.

#### Scenario: Repeated line
- **WHEN** normalized text identical to a cached entry is recognized under the same context
- **THEN** the cached translation is used and no provider request is made

#### Scenario: Context change
- **WHEN** the provider, model, language pair, prompt, or game information changes
- **THEN** both the in-memory and persistent caches are cleared and subsequent lines are translated again

#### Scenario: Late result is cached
- **WHEN** a translation completes after its source line stopped being current but the result belongs to a line that is still displayed or queued
- **THEN** the result is cached in both layers and delivered to that line's reserved slot

## ADDED Requirements

### Requirement: Persistent cache lifecycle
The system SHALL persist cached translations across application restarts under the XDG cache directory and SHALL bound the store by a fixed maximum number of entries and file size. When a limit is reached, it SHALL evict the least recently used entries. When an existing store exceeds a limit at startup, it SHALL keep only the most recently used entries. The cache directory SHALL be owner-only (`0700`) and the cache file SHALL be owner-only (`0600`).

#### Scenario: Hit after restart
- **WHEN** the application restarts and recognized text plus its exact context match an entry written in a previous run
- **THEN** the stored translation is displayed and no provider request is made

#### Scenario: Memory eviction falls back to disk
- **WHEN** an entry has been evicted from the bounded in-memory layer but is still present in the persistent store
- **THEN** a later lookup returns the stored translation without a provider request and promotes the entry back into memory

#### Scenario: Least-recently-used eviction
- **WHEN** the persistent store reaches its entry-count or file-size limit while new translations are being stored
- **THEN** the least recently used entries are removed first and recently used entries remain available

#### Scenario: Oversized store at startup
- **WHEN** the persistent store contains more entries than the fixed limit when the application starts
- **THEN** the most recently used entries are retained, the excess is pruned, and startup is not blocked

#### Scenario: Owner-only storage
- **WHEN** the persistent cache directory and file are created
- **THEN** the directory has mode `0700` and the file has mode `0600`

### Requirement: Persistent cache fault tolerance
A missing, unreadable, truncated, or corrupt persistent cache SHALL NOT prevent the application from starting or translating. The system SHALL use the valid entries that can be recovered before the first unusable record and SHALL otherwise start empty, discard the unusable tail, and rewrite the store when needed. If persistence is unavailable, translation SHALL continue with the in-memory cache and the failure SHALL be logged.

#### Scenario: Missing cache file
- **WHEN** no persistent cache file exists at startup
- **THEN** the application starts normally with an empty cache and the store is created without blocking startup

#### Scenario: Corrupt or truncated cache file
- **WHEN** the persistent cache file cannot be parsed completely at startup
- **THEN** the valid entries before the first unusable record are used, the unusable tail is truncated, and future writes continue from the last valid record

#### Scenario: Unwritable cache location
- **WHEN** the cache directory or file cannot be created or written
- **THEN** translation continues using the in-memory cache and the failure is logged without interrupting the pipeline

#### Scenario: Clean shutdown
- **WHEN** the application shuts down normally
- **THEN** pending cache writes are flushed before the process exits

#### Scenario: Abrupt termination
- **WHEN** the application terminates without a clean shutdown
- **THEN** previously persisted entries remain readable on the next start and only recent unflushed entries may be lost
