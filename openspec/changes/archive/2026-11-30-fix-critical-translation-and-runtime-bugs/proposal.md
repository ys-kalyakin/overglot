# Proposal

## Why

Four defects make translation unreliable in normal use: translations served by a fallback engine are never reused from the cache, the runtime can block on a synchronous Ollama reachability probe, different dialogue lines that happen to translate to the same short phrase are silently dropped, and streamed requests ignore the configured timeout after two seconds. These are small, isolated fixes, but each one causes visible failures for a single desktop user.

## What Changes

- Look up the translation cache across every configured engine identity, in chain order, instead of only the primary engine. A cached fallback result is served without repeating the failed primary attempt. Uncached lines still start from the primary engine.
- Make local-engine health probing non-blocking. Update the probe cadence timestamp on every check, and move the Ollama TCP probe off the runtime thread or serve a cached result so no loop iteration can stall on it.
- Stop suppressing a finished translation, or its streamed partial, only because its rendered text equals the last displayed line. Keep duplicate-line cleanup inside one translation, but remove cross-line suppression that discards a distinct source line. **BREAKING** (behavioral): different source lines may now produce separate rows with identical translated text.
- Honor the configured translation timeout for streamed requests. The time to first content and the idle time between chunks SHALL use the configured deadline instead of a hard-coded two-second cap.
- Add regression coverage for fallback cache reuse, runtime responsiveness with an unreachable Ollama host, different-source identical translations, and a slow first stream chunk.

Out of scope: the other audit findings (KWin exclusion mark handling, Bergamot sidecar read timeout, hygiene note stripping, OCR checksum verification on load, SSE end-of-stream handling, CLI reply handling), UI or configuration changes, and any new dependency.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `translation`: Clarify that cache lookup considers all configured engine identities in chain order; require stream first-content and idle bounds to use the configured timeout; require local-engine reachability checks to not block the runtime loop.
- `auto-translation-pipeline`: Remove cross-line rendered-text suppression; only adjacent duplicate physical lines inside one translation are removed.
- `subtitle-overlay`: Stop collapsing adjacent rows solely because their normalized text is identical, so distinct source lines with the same translation remain visible.

## Impact

- **Affected code:** `crates/overglot-app/src/pipeline/state.rs`, `crates/overglot-app/src/pipeline/heuristics.rs`, `crates/overglot-app/src/runtime/mod.rs`, `crates/overglot-app/src/runtime/engines.rs`, and `crates/overglot-translation/src/client.rs`.
- **Tests:** pipeline cache and duplicate-rendering tests, runtime status/probe tests, and translation client stream-timeout tests.
- **Configuration:** no new settings, schema, or migration.
- **Dependencies:** none.
- **Unchanged:** engine chain order, cache keys, persistent cache format, capture, OCR, settings, and placement behavior.
