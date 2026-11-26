# Proposal

## Why

Live use shows two related OCR-quality failures: the same subtitle can be emitted twice, and frames without readable subtitles can produce garbage text that reaches translation and the overlay. The current OCR filter only checks per-line confidence and minimum character count, and the pipeline compares new text only with the newest line. A duplicate detection box is joined into the assembled text, and a one-frame OCR hallucination becomes a real line because it is not discarded when `NoText` or different text arrives before the settle timer expires. Both failures waste translations, pollute the dialogue history, and make the overlay untrustworthy.

## What Changes

- Collapse duplicate OCR lines produced in the same recognition pass. Lines with identical normalized text are kept once, and overlapping near-duplicates keep the highest-confidence occurrence, so assembly cannot emit the same subtitle twice.
- Add a plausibility filter for recognized text before it is returned as `Text`: reject control/private-use characters, symbol-only noise, degenerate repeated characters, and script content incompatible with the active source language, while preserving valid short interjections, names, numbers, and recognized dialogue-punctuation patterns.
- Make newly recognized lines provisional until the existing settle timer confirms them. If OCR reports `NoText` or a different text before confirmation, the provisional line is discarded without translation or display.
- Treat an exact repeat of an older line as an OCR duplicate when every line recognized after it is still provisional; drop those transient lines and keep the earlier line. A repeat after a confirmed different line remains a new occurrence.
- Add diagnostics counters for discarded provisional lines and suppressed duplicate lines, and document the filtering behavior and its false-positive trade-offs.
- Evaluate a stricter PP-OCRv6 detection box threshold on the existing fixture set; keep it only if all real fixtures and the blank fixture still pass.

Out of scope:

- New OCR models, dictionary-based language scoring, cloud OCR, or image data leaving the machine.
- New user-facing settings, UI controls, or configuration fields.
- Translation prompt or translation-quality changes.
- Semantic duplicate detection: intentionally repeated dialogue after a confirmed different line is still displayed.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `subtitle-ocr`: Add duplicate detection-box suppression and text plausibility filtering before returning recognized text; define the no-text outcome when all candidates are rejected.
- `auto-translation-pipeline`: Add provisional-line confirmation and duplicate-line suppression against recent active lines; define diagnostics for filtered candidates.

## Impact

- **Affected code:** `overglot-ocr/src/text.rs` and `engine.rs` (line geometry, dedupe, plausibility filter), `overglot-app/src/pipeline/state.rs` (provisional lines, duplicate matching, diagnostics), OCR and pipeline tests, and OCR/pipeline documentation.
- **Configuration:** no new fields. Existing `ocr.confidence`, `ocr.min_chars`, and `pipeline.settle_ms` keep their meanings.
- **Dependencies:** no new runtime dependency is expected; text classification can use Rust character predicates and range checks.
- **Privacy:** unchanged. Filtering runs locally and no image data leaves the machine.
- **Performance:** filtering is linear in recognized characters; dedupe is quadratic only in the small number of detected boxes per frame. No additional OCR pass is introduced.
