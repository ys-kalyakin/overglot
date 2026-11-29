# Design

## Context

See `proposal.md` for motivation and the two delta specs for required behavior.

Current flow:

- `overglot_ocr::text::assemble` filters and sorts `TextLine`s, joins them with a space for English and no separator for Japanese, then runs the block-level lexicon check on the flattened string. `TextLine` boxes are discarded after assembly.
- `OcrOutcome::Text.text` is the only text representation the pipeline and prompt receive.
- `Pipeline::handle_text` compares the newest `Line.source` against one incoming string. Growth, jitter, truncation, duplicate identity, and whitespace identity all operate on that single string.
- `PanelEntry.text` is rendered by `overglot_overlay::layout`, whose `TextBuffer` already supports newlines and whose `slot_lines` limit already caps rendered lines per slot.

The game renders a long utterance as two physical lines. The OCR detector may return both lines in one pass, only the top line, or only the bottom line; a later pass may contain the other line. The current representation cannot express “these two lines are one subtitle”, so each case follows a different path.

## Goals / Non-Goals

**Goals:**

- One stable identity for a subtitle regardless of whether OCR returns it on one or two physical lines.
- One translation request, one reserved slot, and one history row for a two-line block.
- Preserve line breaks in the source and render them inside the slot.
- Merge the missing top/bottom fragment when it arrives in a later pass and clearly belongs to the current block.
- Keep independent consecutive subtitles independent.

**Non-Goals:**

- HUD, vehicle-name, or license-plate filtering.
- OCR region selection or detector tuning.
- Static-content idle behavior.
- Translation quality or provider behavior.
- New user-facing settings.

## Decisions

### 1. Serialize physical lines with newline separators

`assemble` will normalize each physical line independently and join them with `"\n"` for both English and Japanese. `OcrOutcome::Text.text` therefore becomes a small multi-line string; `OcrOutcome::from_text` and all callers keep their existing signature.

Normalization rules:

- English: collapse whitespace within each line; preserve the newline separator between lines.
- Japanese: remove whitespace within each line; preserve the newline separator.
- Block-level checks (English lexicon, language inference, duplicate suppression) run on a flattened copy where newlines become spaces, so their behavior does not change.
- A single-line pass contains no newline; existing single-line consumers are unaffected.

**Why not a structured `Vec<TextLine>` or `Vec<String>` outcome?** The pipeline, prompt, cache, and panel all consume text. A structured outcome would require touching every constructor, matcher, and test, while geometry is only needed for the optional coalescing heuristic. Newline text is the smallest contract that preserves the information the specs require; the overlay already understands newlines. If future detector work needs boxes, a separate change can extend the outcome.

### 2. Flatten for identity, preserve newlines for content

Add two normalization helpers in the pipeline: `identity_key(text)`, which removes every whitespace character (including newlines), and `flatten_source(text)`, which collapses whitespace to single spaces. Use the identity form for same-text checks and duplicate matching against older active lines; use the flattened form for growth, jitter, truncation, and similarity; the display-level adjacent-duplicate guard already collapses whitespace.

Keep the original source text with newlines for the line, translation request, prompt, context, and panel entry. The cache key remains the original request text: a line-break variant arriving before translation is the same line and never starts a second request; a variant arriving after translation is refreshed in place. No cache migration is needed.

This makes one-line and two-line OCR variants the same dialogue identity without changing translation-cache lookup semantics.

### 3. Make a multi-line block one `Line`

`handle_text` will treat the incoming normalized block as one source string. The existing `Line` fields already support this: one `seq`, one `revision`, one settle deadline, one display slot. The only changes are identity helpers and source updates:

- A block containing `\n` is not split into separate `Line`s.
- On growth or cross-frame merge, update the source in place, bump the revision, cancel only that line's obsolete request, and restart the settle timer exactly as today.
- Translation and panel entries receive the newline-preserving source.

### 4. Cross-frame fragment coalescing

Add a conservative merge step before the “new line” path:

1. Let `current` be the newest active line and `incoming` the normalized recognition.
2. Work on `flatten_source(current.source)` and `flatten_source(incoming)`.
3. Merge when one of these is true:
   - `incoming` is a strict suffix of `current` (the later pass found the bottom line);
   - `incoming` is a strict prefix of `current` (the later pass found the top line first);
   - `current` ends without sentence punctuation (`.!?…`) and `incoming` starts with a lowercase letter, a dash, or an ellipsis, and the arrival is within the fixed 1500 ms fragment window.
4. On merge, place the two pieces in reading order:
   - prefix + current;
   - current + suffix;
   - current + newline + incoming for the continuation case.
5. If the current line already has a translation, mark the line pending again for the merged revision and re-request translation. The existing growth path handles cancellation and placeholder replacement.

The 1500 ms window is a compile-time constant, not a new setting. It is long enough for a two-line block that is detected in separate frames, but short enough that a genuinely new subtitle usually falls outside it. The lowercase/no-terminal-punctuation rule is English-oriented; Japanese fragments are merged only by the prefix/suffix rules, which is intentionally conservative.

A fragment that does not satisfy a merge rule continues through the existing new-line path. It is counted as unmatched for diagnostics.

### 5. Rendering and panel height

`PanelEntry.text` carries the source newlines and the translation may carry its own newlines. `TextRenderer::shape_fitted` already treats newlines as separate layout runs and counts them through `measure`; `slot_lines` already caps the total. The change therefore needs tests and a small `entry_text` guarantee, not a new renderer:

- A two-line source occupies two rendered lines inside one slot.
- `slot_lines=1` truncates the block with an ellipsis as a whole.
- One-line translations wrap normally and still occupy one dialogue slot.
- Panel height follows rendered lines, not source line count.

### 6. Diagnostics

Add pipeline counters:

- `multiline_blocks`: recognitions whose normalized text contains a newline;
- `line_fragments_merged`: cross-frame fragments merged into the current line;
- `line_fragments_unmatched`: fragments that could have been fragments but became new lines.

Expose them in `publish_status` alongside the existing counters and in `docs/pipeline.md`.

## Risks / Trade-offs

- **Over-merging independent lines** → Require prefix/suffix match or no terminal punctuation plus a lowercase/dash/ellipsis continuation, and a 1500 ms window. Unmatched fragments remain new lines and increment a diagnostic.
- **Under-merging Japanese fragments** → Japanese uses prefix/suffix only; the single-pass newline preservation still handles the common two-line block, and the conservative behavior avoids merging unrelated dialogue.
- **Late translation appears after merge** → Growth logic cancels the obsolete request and reuses the slot; tests cover the placeholder replacement and out-of-order result rules.
- **Newline changes cache keys** → A two-line source is a distinct key from a one-line source. This is a cache miss, never a wrong hit; existing entries remain valid and no migration is required.
- **Existing tests expect space-joined two-line text** → Update them to assert newline-preserved output; update docs that describe assembly.
- **Translation output may not preserve the same line break** → The overlay wraps by width; the contract requires one slot and preserved source line breaks, not identical translation line breaks.

## Migration Plan

No persisted configuration or cache schema changes. Deploying the change updates OCR assembly and pipeline identity in place. Existing translation-cache entries remain readable; two-line sources may miss the old entries and make new provider requests. Rolling back restores the previous flattening behavior; cache entries created under the new keys remain harmless.

## Open Questions

None.
