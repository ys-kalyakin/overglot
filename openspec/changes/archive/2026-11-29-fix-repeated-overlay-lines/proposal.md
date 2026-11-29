# Proposal

## Why

Live play still shows the same translated line more than once in the overlay. Earlier changes suppress duplicate OCR sources, provisional flicker, and adjacent identical rendered rows, but a repeat separated by a pending row, or two different sources that translate to the same text, can still allocate a second visible line. The overlay should compare a newly finished translation with the last translation it is currently showing and refuse to add a second copy.

## What Changes

- Add output-level duplicate suppression in the pipeline: when a finished translation normalizes to the same rendered text as the newest visible translated row, drop the new line, keep the existing row, and do not allocate another slot.
- Treat a translation as rendered physical lines. Collapse adjacent lines with the same whitespace-insensitive identity, so a block such as `A\nA` becomes `A` and `-Нет` / `- Нет` variants compare equal. Compare each line with the last displayed rendered line, drop matching lines, and remove the line entirely when nothing remains.
- Compare only with the newest visible row that has a finished translation. Pending placeholders, partial streamed text, and failure markers are not a comparison target; when no finished translation is visible, the new line is shown normally. The display-level guard also strips adjacent duplicate lines from an entry as a safety net.
- Apply the check to cache hits and provider results before the line enters the visible history, and to results that arrive after a placeholder was already shown. A suppressed line is removed from the line table, visible history, and display queue.
- Withhold a streamed partial that equals the last displayed translation so a duplicate is not rendered while the response is still arriving. If the final translation differs, it is displayed normally; if it matches, the line is suppressed.
- Keep legitimate repeats after a different translated line: the comparison is only with the newest displayed translation, so `A → B → A` still shows the second `A` when `B` is already translated and visible.
- Add a `duplicate_outputs_suppressed` diagnostic and a `duplicate-output` skip reason.
- Document the new layer, its comparison rule, and its trade-offs; add pipeline tests for cached repeats, provider repeats, pending rows, streamed partials, and the preserved `A → B → A` case.

Out of scope:

- Changing translation prompts, cache keys, provider selection, or translation quality.
- Removing the existing source-level duplicate (provisional/recent) or display-level adjacent-row guards; they remain as earlier layers.
- Reworking reserved pending placeholders or delaying every line until its translation is ready.
- Changing overlay placement, typography, history capacity, or settings.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `auto-translation-pipeline`: Add suppression of a finished translation that matches the newest visible translated row, define which rows participate in the comparison, and expose the new diagnostic.

## Impact

- **Affected code:** `crates/overglot-app/src/pipeline/state.rs` (`fill_line`, streamed delta handling, diagnostics, line removal), `crates/overglot-app/src/pipeline/heuristics.rs` (shared rendered-text normalization), `crates/overglot-app/src/runtime/mod.rs` (debug diagnostics log), and pipeline tests.
- **Configuration:** no new fields or settings; behavior applies automatically.
- **Dependencies:** none.
- **Privacy:** unchanged; the comparison runs locally.
- **Performance:** one scan of at most `history_slots + 1` visible lines per finished translation or streamed partial; no extra OCR or translation pass.
- **Trade-off:** when a repeat is suppressed, the overlay keeps the older copy and does not advance to the repeated current line. A pending placeholder for an uncached repeat may appear briefly before the translation confirms the duplicate and removes it.
