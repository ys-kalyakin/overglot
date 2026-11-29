# Proposal

## Why

With instant text reveal and zero settle time, OCR re-reports the same on-screen
phrase with different punctuation, word spacing, or a short HUD-like prefix or
suffix. Each variant is confirmed immediately and starts its own translation
before the previous request or cache entry can help, so the same line is
translated repeatedly and can appear with different wording. Logs show about
18% redundant translation requests in clusters of near-identical sources.

## What Changes

- Add a phrase-identity check for the newest active line before growth, jitter,
  truncation, fragment merging, and new-line allocation.
- Treat punctuation-only and whitespace-only re-reports as the same phrase, and
  tolerate one short, all-uppercase, digit-free token at the start or end.
- Require every digit character to match. A numeric change such as `Only 10` to
  `Only 9` remains a new subtitle and is translated.
- Refresh the existing line without changing its source, revision, translation
  request, or visible slot.
- Expose a `phrase_variants_suppressed` diagnostic counter and a `phrase` skip
  reason.
- Update the pipeline documentation and add pipeline tests for punctuation,
  spacing, junk affixes, numeric changes, and genuine growth.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `auto-translation-pipeline`: extend OCR line identity from whitespace-only
  variants to punctuation and short HUD-like affixes, with digit-sensitive
  matching, and expose the suppression in diagnostics.

## Impact

- `crates/overglot-app/src/pipeline/heuristics.rs`: new phrase-identity helper
  and unit tests.
- `crates/overglot-app/src/pipeline/state.rs`: call the helper in `handle_text`
  and add the diagnostic counter.
- `crates/overglot-app/src/runtime/mod.rs`: include the counter in the periodic
  diagnostics log.
- `crates/overglot-app/tests/pipeline.rs`: integration coverage.
- `docs/pipeline.md` and `openspec/specs/auto-translation-pipeline/spec.md`:
  behavior and diagnostics documentation.

No configuration, cache-key, provider, or overlay contract changes. The
in-progress translation-history work is left untouched.
