# Design

## Context

See `proposal.md` for motivation. In-place reconciliation currently matches a
recognized block to the previous frame only when `identity_key` (whitespace
removed) is exactly equal and the rectangles overlap. Every other re-read is
treated as new text. Panel mode already solves the same OCR problem with
`phrase_identity` and `is_jitter` in `crates/overglot-app/src/pipeline/heuristics.rs`.
The in-place path bypasses those helpers.

## Goals / Non-Goals

**Goals:**

- Reuse the existing text-variant heuristics for in-place reconciliation.
- Keep the card id, source, pending request, and completed translation when a
  variant is matched.
- Preserve the existing behavior for genuinely new dialogue lines.

**Non-Goals:**

- Changing panel-mode matching.
- Changing the previous-phrase animation or its exact-text guard.
- Adding configuration or provider changes.
- Retranslating a variant to the new wording.

## Decisions

### Reuse `phrase_identity` and `is_jitter`

Match order for each current block against the previous frame:

1. Exact `identity_key` match, as today.
2. `phrase_identity(old, current)`, which accepts whitespace/punctuation
   differences and short uppercase OCR affixes.
3. `is_jitter(old, current, config.similarity)`, which accepts a small
   character-level difference but never a longer text.

All three require overlapping rectangles. This mirrors the proven panel path
and avoids a third similarity implementation. Character-level jitter is limited
to blocks of at least 8 characters on both sides: short lines such as
`最初の台詞` and `二番目の台詞` legitimately differ by one meaningful character
and must stay separate. Alternative considered: lower the exact-match bar to a
fixed edit distance; rejected because it would ignore the existing length-aware
thresholds and config value.

### Keep the original source on a variant match

When a variant matches, update only `rect` and `language`. Keep `source`,
`id`, `translation`, and any pending request. The translation already
corresponds to the accepted source, and cache keys and the pending request were
built from it. Replacing the source without retranslating would make the stored
source and translation disagree. This differs from the panel path, which
updates the source because panel lines are re-translated through their own
lifecycle.

### No previous-phrase change

`attach_in_place_previous` still compares exact rendered text. A matched
variant never creates a new card, so no transition starts. If the rectangle
changed enough to redraw, the translation text is unchanged and the exact-text
guard already suppresses the previous phrase.

### Diagnostic counter

Add `Diagnostics::in_place_variants_matched` and increment it for
non-exact matches. This makes the fix observable in debug logs without adding
new log volume on every frame.

## Risks / Trade-offs

- **A genuine one-character change may be treated as OCR noise.** → The
  existing `is_jitter` threshold and overlapping-rectangle requirement keep this
  conservative; panel mode already accepts the same trade-off.
- **A match could bind a new line to a nearby old card.** → Geometry must
  overlap, and the text must pass `phrase_identity` or `is_jitter`; a clearly
  different line falls through to a new card.
- **CJK text without spaces has fewer anchors.** → `phrase_identity` still
  handles punctuation and `is_jitter` compares characters directly.

## Migration Plan

No data or configuration migration. The change ships with the next build and
can be rolled back by restoring the exact-match branch.

## Open Questions

None.
