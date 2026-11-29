# Design

## Context

See `proposal.md` for motivation and the spec delta for required behavior.

`Pipeline::handle_text` already has a whitespace-only identity branch that
refreshes `Line.source` without a new revision or request. It runs before
growth, jitter, truncation, fragment merging, and new-line allocation. The
remaining gaps are punctuation-only variants and short HUD-like affixes; the
latter currently reach `merge_fragment` or `is_growth`, cancel the in-flight
request, and start a new translation.

The pipeline is a pure state machine. OCR text enters through `handle_text`,
line state lives in `Line`, and diagnostics live in `Diagnostics`. Translation
requests are keyed by sequence and revision, so any change that keeps the
existing revision also keeps the existing request valid.

## Goals / Non-Goals

**Goals:**

- Suppress re-translation when OCR changes only punctuation, whitespace, or one
  short HUD-like affix on the newest active line.
- Keep the existing line, revision, request, and visible slot.
- Store the cleanest source (candidate without a stripped affix).
- Make the suppression observable through diagnostics and tests.

**Non-Goals:**

- Changing cache keys, fuzzy lookup, settle/linger timing, OCR cadence, or
  provider behavior.
- Filtering HUD labels before OCR or changing `looks_like_dialogue`.
- Suppressing repeats after the line has been cleared or after a different
  confirmed line.
- Making the affix length configurable.

## Decisions

### Pure phrase-identity helper in `heuristics.rs`

Add `phrase_key(text) -> String` and
`phrase_identity(previous, candidate) -> Option<String>` next to the existing
identity helpers. `phrase_identity` returns the source text to store when the
candidate is the same phrase, or `None` when it is a different phrase.

Alternative considered: compare in `state.rs` only. Keeping the normalization
in `heuristics.rs` matches the existing pure helpers, makes the edge cases unit
testable, and avoids growing `handle_text`.

### Normalize by keeping alphanumeric characters only

`phrase_key` retains every `char::is_alphanumeric` character and removes
whitespace and punctuation. It is case-sensitive and keeps digits. This
subsumes the existing whitespace identity and covers dropped or changed
punctuation.

Case folding was rejected: OCR case changes are rarer than intentional
case differences, and folding could merge lines that differ only in a name or
acronym.

### One short uppercase affix, with guards

`phrase_identity` first checks exact `phrase_key` equality. If that fails, it
examines the first and last alphanumeric runs of the candidate:

- the run must be at most four characters;
- every character must be uppercase;
- it must contain no digit;
- the core after removing the run and adjacent separators must have the same
  `phrase_key` as the previous source;
- the core must contain at least eight alphanumeric characters;
- a trailing affix is accepted only when the previous source ends with
  sentence punctuation (`ends_sentence`).

The first matching side wins and the core is returned. This covers `GIN` and
`HUD`, rejects digit-bearing plate/score affixes such as `LCG374` and `9.1`,
and avoids phrase-identity suppression for short interjections such as `Hi!`;
normal growth or new-line rules still apply. Rejecting a second affix
keeps the rule conservative.

Alternative considered: arbitrary fuzzy suffix/prefix matching. It would catch
more HUD noise but needs a similarity threshold and risks merging genuine
changes; the pinned examples do not need it.

### Integrate before growth and fragment merging

Replace the `same_text_ignoring_whitespace` branch in `handle_text` with
`phrase_identity`. Keep the exact-source fast path before it so an unchanged
recognition does not increment the new counter.

On a match:

- set `Line.source` to the returned core and recompute `Line.sentence_end`;
- update `Line.last_changed_ms`;
- leave `revision`, `state`, `translation`, and the reserved slot untouched;
- do not cancel or start a translation request;
- increment `Diagnostics.phrase_variants_suppressed`;
- set `last_skip_reason = Some("phrase")`;
- call `update_state` and `refresh_panel` as the existing refresh branch does.

The branch must stay before `is_growth` and `merge_fragment`; otherwise a
`GIN ` prefix is treated as growth and retranslated.

Alternative considered: coalesce requests for a short window before dispatch.
That would delay every translation and still allow noise after the window;
phrase identity removes the redundant work without changing latency.

### Diagnostics

Add `phrase_variants_suppressed: u64` to `Diagnostics`, defaulting to zero.
Include it in the periodic runtime debug log next to `duplicates` and
`truncated`, and document it with the `phrase` skip reason. No new config or
persistent state.

### Tests

Unit-test `phrase_identity` for punctuation, whitespace, prefix/suffix affixes,
digit changes, case changes, short cores, non-uppercase affixes, digit-bearing
affixes, and trailing affixes without sentence punctuation.

Add pipeline integration tests using the existing `Harness` with
`settle_ms: 0` and `min_visible_ms: 0`:

- punctuation-only variant reuses the line and request;
- `GIN` prefix and `HUD` suffix reuse the line and request;
- digit change creates a new line and translation;
- genuine growth still retranslates;
- interior change creates a new line;
- short core with an affix is not phrase identity and is translated again
  (growth or new line as normal);
- source stored for an affix variant excludes the affix;
- diagnostics counter and skip reason match the outcomes.

Keep `repeat_after_a_confirmed_line_is_a_new_occurrence` and the existing
spacing tests passing.

## Risks / Trade-offs

- **Intentional all-caps affix is swallowed** (for example `STOP` before a long
  complete line) → caps at four characters, digit-free, all-uppercase, core at
  least eight characters, trailing only after sentence punctuation; custom
  filters remain available for known HUD labels.
- **Punctuation-only variants update the source while a request is in flight**
  → the revision is unchanged and the request remains valid for the same
  phrase; the translation result is kept, and only `Line.source` changes.
- **Digit-bearing HUD prefixes or suffixes still retranslate** (`LCG374`,
  `9.1`) → intentional: digits are meaningful, as requested; custom filters or
  a future HUD-specific rule can cover them.
- **Case-only OCR changes are not suppressed** → conservative choice to avoid
  merging case-meaningful lines; can be relaxed later if logs show it matters.

## Migration Plan

No data, config, or cache migration. The change ships with the application
binary. Rollback is a code revert; existing cached translations remain valid.
