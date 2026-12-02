# Proposal

## Why

In in-place mode a fast translation engine can finish translating an OCR reading
before the next frame is captured. If that next frame re-reads the same on-screen
phrase with a tiny difference (punctuation, spacing, or one misread character), the
pipeline treats it as changed text: it cancels the displayed card, requests a second
translation, and animates the old translation above the new one as a "previous
phrase". The user sees the same line slide up and reappear with slightly different
wording. Slower engines hide the bug because their first result arrives after the
variant has already been superseded.

## What Changes

- In-place block reconciliation SHALL treat small OCR re-read variants of the same
  phrase as the same block, not as changed text.
- A matched variant SHALL keep the existing card, translated source, and
  translation, update only its geometry, and SHALL NOT issue a second
  translation request or trigger a previous-phrase transition.
- Genuine text changes SHALL still replace the card and request a new translation.
- The variant match SHALL be counted in pipeline diagnostics so the behavior is
  visible in debug logs.
- Regression tests SHALL cover both fast and slow translation completion orders.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `auto-translation-pipeline`: In-place block reconciliation changes how OCR
  re-read variants are matched and when an existing translation is reused.

## Impact

- `crates/overglot-app/src/pipeline/state.rs` — in-place reconciliation and
  previous-phrase attachment.
- `crates/overglot-app/src/pipeline/heuristics.rs` — shared text-variant comparison.
- `crates/overglot-app/src/runtime/mod.rs` — periodic diagnostics include the new
  counter.
- `crates/overglot-app/tests/pipeline.rs` — regression coverage for fast and slow
  engines.
- No overlay rendering, configuration, provider, or public API changes.
