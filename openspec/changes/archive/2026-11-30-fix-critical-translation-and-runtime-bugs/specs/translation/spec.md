# Spec Delta

## ADDED Requirements

### Requirement: Fallback cache lookup
When multiple engines are configured, a cache lookup SHALL consult every engine identity in chain order before an engine request is made. A hit under a fallback engine identity SHALL be served immediately without contacting the primary engine, and uncached lines SHALL still start with the primary engine.

#### Scenario: Fallback result is reused
- **WHEN** an identical line is recognized after a fallback engine previously served and cached it under the same context
- **THEN** the fallback cache entry is served and no engine request is made

#### Scenario: Uncached line starts at the primary
- **WHEN** no configured engine identity has a cache entry for the line
- **THEN** the translation chain starts with the primary engine

#### Scenario: Chain order chooses among multiple hits
- **WHEN** entries exist under more than one configured engine identity
- **THEN** the earliest engine in chain order serves the translation

### Requirement: Configured streaming deadline
For streamed translation requests, the time to first content and the idle time between content chunks SHALL use the configured translation timeout. The system SHALL NOT shorten either bound to a fixed value below the configured timeout, and a stream exceeding the configured bound SHALL be abandoned as a timeout.

#### Scenario: Slow first chunk within the configured timeout
- **WHEN** the configured timeout is longer than two seconds and the first stream chunk arrives after two seconds but before the configured deadline
- **THEN** the request continues and its translation is not failed for timeout

#### Scenario: Stream stalls beyond the configured timeout
- **WHEN** a streamed response delivers no content for longer than the configured timeout
- **THEN** the request is abandoned and the timeout failure is reported

### Requirement: Non-blocking local engine health checks
Local-engine reachability checks SHALL NOT block the runtime loop. The system SHALL perform checks at the configured cadence, SHALL advance the cadence timestamp on every check even when no pipeline is active, and SHALL expose cached or asynchronously obtained health state in status.

#### Scenario: Unreachable Ollama without a pipeline
- **WHEN** the configured Ollama host is unreachable and no pipeline is active
- **THEN** the runtime loop keeps processing commands instead of blocking on a connection attempt

#### Scenario: Checks stay on cadence
- **WHEN** local-engine status is refreshed repeatedly
- **THEN** checks occur no more often than the configured cadence and the exposed state eventually reports the host as unreachable
