# Proposal

## Why

In-place mode consumes per-block OCR output directly and never runs the pipeline's
pre-translation text gates: custom OCR filters, the minimum text length, and the
dialogue plausibility heuristic are all applied only on the panel text path. A profile
whose regexes suppress vehicle plates, HUD codes, or specific labels therefore sends
those blocks to the translation engine in in-place mode and renders the result as a
card. This is exactly the mode where a stray plate or HUD label becomes a visible
overlay with garbage, and it violates the existing requirement that custom filters apply
to each recognized text block.

## What Changes

- Apply the active profile's custom regex filters to every in-place OCR block before
  block reconciliation, queueing, cache lookup, and translation. Matched fragments are
  removed; a block emptied by filtering produces no card and no request.
- Apply the dialogue plausibility heuristic to the cleaned block text so plate-like,
  counter-like, and short all-caps HUD fragments do not become cards even without a
  custom filter. This also covers OCR blocks that were emptied by a filter, so they
  never reach the translator.
- Keep `min_text_chars` out of the in-place path. In-place mode exists for menus, HUD
  labels, and short interface text, and the default minimum of 15 would hide most of
  them. The custom filters and plausibility rules are the in-place garbage gates.
- Reuse the existing filter and plausibility helpers for both panel and in-place paths
  so their behavior cannot drift apart again.
- Remove cards and cancel pending translations for blocks that are filtered out or
  disappear. When every block is filtered out, follow the existing in-place no-text
  grace instead of leaving stale cards.
- Reflect per-block rejections in the existing pipeline diagnostics and skip reason.
- Update the EN/RU guide to state that custom filters and the plausibility rules apply
  per block in in-place mode, and that `min_text_chars` remains panel-only.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `auto-translation-pipeline`: custom filters and the dialogue plausibility rules now
  explicitly cover each in-place OCR block, including empty-after-filter and
  stale-card cleanup behavior.

## Impact

- `crates/overglot-app/src/pipeline/state.rs`: per-block in-place filtering and
  rejection lifecycle.
- `crates/overglot-app/src/pipeline/heuristics.rs`: no behavior change expected; reused
  helpers.
- `crates/overglot-app/tests/pipeline.rs`: in-place filter, plausibility, short-label
  exemption, stale card, and diagnostics tests.
- `docs/book/en/src/` and `docs/book/ru/src/`: OCR/filter and in-place behavior notes.
- No config keys, profile schema, cache schema, translation-provider, or overlay
  rendering changes.
