# Proposal

## Why

Game subtitles are frequently rendered as two physical lines, but OCR currently flattens them into one space-separated string and the pipeline has no concept of line boundaries. The same utterance can therefore arrive as one run-on entry, two separate entries, or one visible line plus one dropped fragment, depending on which boxes the OCR pass detected. Live logs show both failure modes in the same conversation, so subtitles cannot be matched, translated, or displayed consistently.

## What Changes

- Preserve the physical lines returned by one OCR pass instead of joining every detection with a space or no separator. The normalized subtitle block keeps its line breaks and line count.
- Treat a multi-line OCR block as **one subtitle line** in the pipeline: one settle timer, one translation request, one cache entry, one reserved display slot, and one history row.
- Preserve the line breaks in the overlay: a two-line source is rendered as up to two text lines inside its existing slot, still bounded by `overlay.slot_lines`.
- Reconcile OCR fragments that arrive across frames. When a later recognition is a prefix, suffix, or adjacent continuation of the current block, merge it into that block instead of starting a new subtitle. Independent stacked lines still become separate subtitle lines.
- Make line identity consistent across one-line and two-line OCR variants: whitespace and line-break differences are the same subtitle; length/similarity checks use the flattened text.
- Add diagnostics for multi-line blocks, merged fragments, and unmatched fragments so the behavior can be verified without debug builds.
- Update OCR, pipeline, overlay, prompt/cache tests, fixtures, and the OCR/pipeline documentation.

Out of scope: HUD and license-plate filtering, the static-content idle mode, subtitle-region selection, translation quality, and changing user-facing settings. This change adds no configuration fields and no new provider behavior.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `subtitle-ocr`: reading-order assembly returns a multi-line subtitle block with preserved physical line boundaries instead of a flattened string; duplicate suppression still keeps one occurrence per physical line.
- `auto-translation-pipeline`: a multi-line block is one dialogue line; line identity, settling, growth, duplicate/truncation checks, display queue, and diagnostics account for line breaks and cross-frame fragments.

## Impact

- `crates/overglot-core/src/ocr.rs`: OCR outcome shape or text contract for multi-line blocks.
- `crates/overglot-ocr/src/text.rs` and `engine.rs`: assembly, normalization, duplicate suppression, and assembly tests.
- `crates/overglot-app/src/pipeline/state.rs` and `heuristics.rs`: line identity, settle/growth/truncation, fragment coalescing, panel content, diagnostics.
- `crates/overglot-overlay/src/layout.rs` and `crates/overglot-core/src/overlay.rs`: rendering and tests for preserved line breaks within one slot.
- Translation prompt/context/cache tests where the source text now contains newlines.
- `docs/ocr.md`, `docs/pipeline.md`, `docs/overlay.md`, and OCR/pipeline fixtures.
- No persisted configuration migration. Existing translation-cache entries remain valid; two-line sources are new cache keys.
