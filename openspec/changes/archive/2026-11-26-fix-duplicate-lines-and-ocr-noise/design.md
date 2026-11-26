# Design

## Context

See `proposal.md` for the motivation. The current OCR path is:

`PpOcrV6Engine::recognize` → `pure-onnx-ocr` result boxes → `TextLine { text, confidence, x, y }` → `assemble` in `overglot-ocr/src/text.rs`.

`assemble` currently filters by confidence and `min_chars`, joins boxes in reading order, normalizes them, and infers the language. It has no text-plausibility check and no duplicate-box handling. `TextLine` does not retain box size, so overlapping detections cannot be compared geometrically.

The pipeline path is `Pipeline::handle_text` in `overglot-app/src/pipeline/state.rs`. A new text immediately creates a `Line` with `stable = false` and a settle deadline. `Tick` promotes every line whose deadline expired. `NoText` does not remove unstable lines, so a one-frame OCR hallucination is still promoted and translated. Duplicate suppression compares incoming text only with `lines.back()`, so a transient different line between two identical OCR results causes a second copy of the same subtitle to be allocated.

The existing `subtitle-ocr` and `auto-translation-pipeline` specs already define confidence filtering, explicit no-text, settle behavior, jitter/growth, duplicate suppression, and diagnostics. This change adds behavior at the same boundaries without changing the capture, translation, or overlay contracts.

## Goals / Non-Goals

**Goals:**

- Make the same recognized subtitle content produce at most one line, one translation, and one visible slot per occurrence.
- Prevent transient OCR garbage from entering the line table, translation scheduler, or overlay.
- Preserve the existing fixtures: two Japanese lines, two English lines, and the blank frame must still pass.
- Keep the change local, synchronous, and cheap: no extra OCR pass, no new runtime dependency, no new user-facing setting.
- Make filtering decisions observable in diagnostics and tests.

**Non-Goals:**

- Semantic duplicate detection or translation-quality changes.
- A new OCR model, dictionary lookup, language model, cloud OCR, or image upload.
- Rejecting all non-subtitle UI text or HUD text; region selection remains the user's tool for that.
- Changing translation prompts, caches, scheduling limits, overlay layout, or configuration schema.
- Hiding duplicates only at render time while still translating them.

## Decisions

### D1. Use complementary layers instead of one threshold

The filter is layered because no single signal separates subtitles from OCR garbage:

1. Same-pass duplicate suppression removes duplicated detection boxes.
2. A plausibility filter rejects text that is not credible subtitle content.
3. Provisional-line confirmation discards text that does not survive the settle window.
4. Recent-duplicate suppression returns to an earlier active line when a transient line intervened.
5. A stricter detection box threshold is evaluated separately and kept only if the fixture set proves it safe.

The layers address different failure modes: duplicate boxes, static false positives, transient false positives, and repeated-text flicker. Confidence alone is insufficient; the OCR spike already recorded a real recognition error with confidence 0.969, and a recognizer can assign high confidence to a false crop.

Alternatives considered:

- **Confidence threshold only.** Cheapest, but does not catch high-confidence garbage or duplicated boxes.
- **Temporal double-OCR confirmation.** Run OCR again after a delay and require the same text. It adds 130–180 ms per candidate, and for a static frame the same input yields the same deterministic false positive, so it does not solve the static case.
- **Image-level text detector before OCR.** More expensive and needs its own tuning; deferred.
- **Dictionary or n-gram plausibility scoring.** Stronger semantics but adds a large data dependency, licensing work, and per-frame cost; deferred.

### D2. Collapse duplicate detections in the OCR pass

`TextLine` gains optional box geometry (`width`, `height`, or right/bottom edges). The existing `TextLine::new` remains usable for tests; the engine fills the geometry from the polygon's minimum and maximum coordinates.

Before reading-order assembly:

- Normalize a comparison key with NFKC and removed whitespace.
- If two lines have the same key, keep exactly one. Prefer the highest confidence, then the larger box.
- If two boxes overlap substantially (for example IoU ≥ 0.5) and their text is near-identical (for example similarity ≥ 0.85), keep the higher-confidence line.
- If overlapping boxes contain clearly different text, keep both; one may contain a different part of the line.
- Do not merge disjoint lines merely because their text is similar.

Exact duplicate text is collapsed even when boxes are disjoint. A frame that contains the same full subtitle twice is overwhelmingly a detector duplication, and the user explicitly wants no repeated line. The cost is that a deliberate two-line layout repeating the same text loses one copy; that case is rare and preferable to the current failure.

The comparison is quadratic in the number of detected boxes, which is expected to be one to four for a subtitle region.

### D3. Reject implausible text before assembly

Plausibility is evaluated after the existing confidence and `min_chars` filters, and after language inference, because the allowed character set depends on the language.

Rules:

- Reject control characters, private-use code points, replacement characters, and unassigned/invisible formatting characters.
- Compute the ratio of characters allowed for the active language. Reject a line below a conservative ratio so a single unusual character in a valid line does not fail it.
  - Japanese allows kana, CJK ideographs, Latin letters, digits, and Japanese/common punctuation.
  - English allows Latin letters (including extended Latin), digits, and common punctuation; dominant kana/CJK content is rejected when English is explicitly configured.
  - `auto` infers the language from the raw joined candidates first, then applies the corresponding set.
- Reject text dominated by symbols or punctuation. Require a minimum ratio of letters, digits, kana, or ideographs.
- Reject degenerate repetition: very long runs of a single character, or a long line with only one or two distinct visible characters.
- Preserve exact dialogue-punctuation patterns used for silence, hesitation, or emphasis (`…`, `……`, `——`, `!?`, `?!`, and their Japanese equivalents). Arbitrary symbol soup is not preserved.
- Keep the user-facing `ocr.confidence` threshold as the confidence rule. Do not add a hidden higher threshold that silently overrides the configured value.

The filter does not try to reject plausible-looking UI text such as numbers or names. That is outside the OCR contract and is better handled by choosing a subtitle-only region.

### D4. Treat new lines as provisional until the settle timer confirms them

Add a `confirmed` flag to the pipeline `Line`:

- `start_new_line` creates the line with `confirmed = false`, `stable = false`, and a settle deadline.
- When the deadline expires in `on_tick`, the line becomes stable and `confirmed = true`; this is also when `lines_recognized` is incremented.
- If `NoText` arrives, every line with `confirmed = false` is removed before the existing linger logic. Since such a line is not stable, it has no display queue entry and no translation request; removal is only line-table cleanup.
- If a different text arrives, `start_new_line` first removes the trailing provisional line, then creates the new provisional line. At most one provisional line can exist at the tail because starting a new line removes it; a confirmed line that grew remains confirmed and is never removed by this path.
- Growth during the provisional phase keeps the same line and refreshes its deadline; this preserves typewriter behavior.
- A line that has already been confirmed remains confirmed if it grows later. If the source then becomes empty, existing history/linger behavior applies; it must not be dropped as provisional.

A separate candidate type was considered. Reusing `Line` requires less churn in queueing, growth, and tests, and keeps the state machine legible. The trade-off is that a genuine subtitle that appears for less than the settle time and is then replaced by a different text is discarded. At the default 4 FPS and 500 ms settle time that is roughly one frame, which is not reliably readable and is the price of rejecting transient garbage. A future option could bypass the gate for very high-confidence lines, but that would weaken the filter and is not part of this change.

### D5. Suppress a repeat only when all intervening lines are provisional

`handle_text` keeps its current order:

1. Same as the newest line: refresh it.
2. Growth of the newest line: update in place.
3. Jitter of the newest line: ignore or keep the completed source as today.
4. Exact match with an older active line: if every line after that match is provisional, remove those provisional lines, refresh the matched line, and return without allocating a new slot or request.
5. Otherwise create a provisional new line.

This rule is deliberately narrower than a fixed time window:

- A flicker `A → B → A`, where B never survives the settle window, is an OCR duplicate: B disappears and A remains current.
- A genuine `A → B → A`, where B is confirmed, is a real repeated dialogue line: A is allocated again and may reuse the translation cache.
- No arbitrary “duplicate window” setting is needed; provisional status is the signal that the intervening text was transient.

A fixed 1–2 second duplicate window was considered and rejected because it would suppress legitimate repeated dialogue after a real line. Matching only the newest line was the current bug. Matching the entire history without the provisional condition would suppress intentional repeats.

### D6. Evaluate a stricter detection threshold, but do not assume it

The model configuration currently uses PaddleOCR's `box_thresh: 0.45` and `thresh: 0.2`. `pure-onnx-ocr` exposes `det_box_threshold` and `det_threshold` builder options, but does not expose the per-box detection score in `OcrResult`. Raising the box threshold is therefore the only way to discard weak candidates before recognition.

The implementation will benchmark the existing fixtures with the model defaults and with a stricter box threshold (for example 0.6). If every real fixture retains its expected text and similarity, and the blank fixture still returns no text, the stricter value becomes the engine default. If any fixture regresses, the model default remains. This is a measured tuning step, not a reason to fork the OCR crate.

### D7. Diagnostics and observability

Add two counters to `Pipeline::diagnostics()`:

- `transient_lines_dropped`: provisional lines removed by `NoText` or by replacement with a different text.
- `duplicate_lines_suppressed`: repeats collapsed because all later lines were provisional.

Extend the existing `last_skip_reason` vocabulary with `provisional` and `duplicate` where appropriate. OCR filtering can log rejected counts and reasons at debug level; extending `OcrOutcome` with a statistics payload is unnecessary API churn for this change.

### D8. Do not add settings

The existing `ocr.confidence`, `ocr.min_chars`, and `pipeline.settle_ms` remain the only relevant user controls. Internal thresholds are constants documented in `docs/ocr.md` and `docs/pipeline.md`. This avoids a configuration migration, UI work, and a new failure surface. If real-world data later shows a need for strict/balanced/off modes, that can be a separate change.

## Risks / Trade-offs

- **A very short but real subtitle is discarded before confirmation.** Mitigation: the line is only discarded when `NoText` or a different text replaces it before the settle deadline; a static or typewriter line is confirmed normally. Document the behavior, and keep the gate bypassable only in a future explicit setting.
- **A valid line made mostly of punctuation is rejected.** Mitigation: preserve known silence/emphasis patterns, and keep the symbol threshold conservative.
- **A deliberate two-line subtitle repeating identical text loses one line.** Mitigation: accept the rare case; duplicate output is the reported problem and exact duplicate lines in one frame are almost always detector duplication.
- **A plausible-looking false positive survives all filters.** Mitigation: the detection-threshold experiment, provisional confirmation, and diagnostics; a semantic dictionary is out of scope.
- **A confirmed different line prevents duplicate suppression.** This is intentional: a real intervening line makes the repeat a new occurrence, preserving intentional repetition.
- **Provisional removal interacts with linger and pending translations.** Mitigation: only unconfirmed lines are removed; confirmed lines, display-queue entries, and translation requests are untouched. Tests cover `NoText` with and without confirmed history.
- **Raising the detection threshold hides faint subtitles.** Mitigation: measure against all fixtures and keep the model default on any regression.
- **The O(n²) duplicate check grows with many boxes.** Mitigation: subtitle regions normally yield a handful of boxes; cap or skip geometry checks if a future frame produces an unusually high count.

## Migration Plan

No configuration or data migration is required. The behavior applies immediately after upgrade; existing cached translations remain valid. Rollback is a code revert; no persistent state changes. Documentation and fixture tests are updated in the same change.

## Open Questions

- Should the dialogue-punctuation allowlist include decorative marks such as `♪`, `♡`, or `♥`? The initial set covers silence/emphasis only; adding decorative marks can be decided after observing real subtitles.
- Is the stricter detection box threshold safe on the fixture set? The task measures it and keeps the model default if any fixture regresses.
