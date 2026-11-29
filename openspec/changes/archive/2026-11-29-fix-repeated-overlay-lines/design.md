# Design

## Context

See `proposal.md` for the symptom. The relevant current behavior:

- `Pipeline::handle_text` compares incoming OCR text with the newest pipeline line, then with older active lines only when every intervening line is still provisional. These are source-level guards.
- A stable line is enqueued for display before its translation request. A cache hit calls `fill_line` in the same tick, before `pump_display` shows the placeholder; a provider result arrives later, after the placeholder may already be visible.
- `fill_line` currently marks any non-empty, non-echo translation ready, adds it to the translation context, and refreshes the panel.
- `panel_content` collapses adjacent rows with identical rendered text, but a pending row between two equal translations resets the comparison and both ready rows survive.
- `on_translation_delta` renders streamed partial text directly into the pending slot.

The failure therefore needs a third, output-level layer: compare finished translation text with the newest translation the panel is already showing, not with OCR source text and not only with the immediately adjacent row.

## Goals / Non-Goals

**Goals:**

- A finished translation whose rendered text equals the newest visible finished translation never adds a second row or slot.
- The existing translated row remains visible; the repeated line is removed without polluting dialogue history or translation context.
- Cache hits are suppressed before a placeholder is shown; provider results are suppressed after a placeholder, removing that placeholder.
- Streamed partials do not briefly render a duplicate of the last finished translation.
- Legitimate repeats after a different finished line continue to display.
- The decision is observable through diagnostics.

**Non-Goals:**

- Changing OCR, translation prompts, cache keys, or provider behavior.
- Replacing the existing source-level duplicate guards or the display-level adjacent-row collapse.
- Delaying every line until its translation is ready; pending placeholders remain.
- Changing overlay layout, history capacity, placement, or settings.

## Decisions

### D1. Compare at translation acceptance, not at OCR recognition

The duplicate identity is the rendered translation, so the check belongs where a final translation exists: `fill_line` for cache hits and provider results, and `on_translation_delta` for streamed partials. Comparing OCR source earlier would miss different sources that translate to the same text; comparing in the overlay would be too late, because the line would already own a history slot, a display-queue entry, and translation context.

`fill_line` checks before mutating the target line. `on_translation_delta` checks the stripped partial before assigning `line.partial`. This ordering lets a cache-hit duplicate be removed before `pump_display` ever shows its placeholder.

### D2. Compare with the last rendered line of the newest visible finished translation

The comparison target is found by scanning `visible` from newest to oldest and taking the first line that is `displayed`, has `state == Ready`, and has a non-empty `translation`. The target's own sequence is excluded, and the target is the **last rendered physical line** of that translation, not the whole string. A multi-line block therefore compares its bottom line with the next block's first line.

- Pending placeholders, partial text, and `Failed` markers are not comparison targets.
- Pending rows do not break the comparison: in `A (ready) → B (pending) → C`, a finished `C` equal to `A` is still a repeat.
- If a different finished line is newer than `A`, that line is the target. `A → B (ready) → A` therefore displays the second `A`, preserving intentional repeats after a genuinely different translated line.
- If no visible line has a finished translation, the new line displays normally.
- The scan is bounded by `history_slots + 1` (at most five entries), so no index or cache is needed.

The target is derived from pipeline state rather than `last_shown`: `last_shown` may lag behind accepted updates, while `visible` is the authoritative set that the next panel will render.

### D3. Use panel normalization for display, whitespace-insensitive identity for duplicates

A translation is split into trimmed physical lines; empty lines are ignored. For duplicate comparison, a line's identity is the existing `identity_key` form that removes all whitespace. This is what makes `-Нет` and `- Нет` equal, and it matches the OCR-source identity rule already used by the pipeline. The rendered text keeps its original spacing and punctuation; only the comparison key is normalized. The display-level guard still uses `rendered_text_key` (whitespace runs collapsed) and remains case- and punctuation-sensitive for the safety-net comparison.

The earlier whole-string comparison used `rendered_text_key` and missed a translation such as `A\nA` when the displayed row was `A`: the two rendered strings differ even though every displayed line is a repeat. The line-level key fixes that case without hiding two distinct lines.

### D4. Remove the repeated line instead of keeping it hidden

`fill_line` uses the existing `remove_line` path when a repeat is detected. That removes the line from `lines`, `visible`, and `display_queue`, matching the existing echo-only translation path.

- If the line was still queued, no placeholder was shown and the panel does not change.
- If the line was already displayed as a placeholder, removing it removes that slot; the existing translated row and unrelated pending rows stay.
- The translation has already been stored in the cache before `fill_line` (provider path) or came from the cache (cache path), so removing the line does not affect later cache hits.
- The translation context is not updated for a suppressed line; it should not influence later prompts.
- No request is cancelled: a cache hit has no pending request, and the provider path removes its pending request before calling `fill_line`.

A hidden-but-retained line was considered. It would absorb repeated OCR of the same source, but would remain in the line table and affect recent-duplicate scans, context filtering, and eviction without ever rendering. Removal is simpler, matches an existing path, and keeps the invariants around `visible` ownership intact. The cost is that a repeated source that differs from the new `lines.back()` may allocate and cache-hit again on later changed frames; that path is cheap and never reaches the panel.

### D5. Withhold duplicate streamed partials

`on_translation_delta` applies the same rendered-line filter to the visible partial after context-echo stripping. A partial line that matches the last displayed line is dropped, adjacent duplicate partial lines are collapsed, and `line.partial` is set to the remaining text. If nothing remains, it is left `None`, so the slot keeps its configured placeholder instead of showing a duplicate. A later partial that diverges is rendered normally. If the final text still matches, the normal `fill_line` check removes the line.

This is a presentation check only: it does not mark the line ready, cancel the request, or increment the final duplicate counter. A stream that never diverges remains pending until its final result, then follows D4.

### D6. Diagnostics

Add `duplicate_outputs_suppressed: u64` to `Pipeline::diagnostics()` and the `duplicate-output` value to the `last_skip_reason` vocabulary. Increment the counter only when a finished translation is removed by D4. Partial withholding does not increment it because no line was suppressed yet. `lines_translated` is not incremented for a removed line; the new counter records the outcome instead. A cache-hit repeat is removed before display, so `lines_displayed` does not count it. A provider repeat may already have been counted as a displayed placeholder; removing it frees the slot, and the new counter records the suppression. The runtime debug diagnostics log includes the counter so a live check can read it.

### D7. Keep the existing layers

The source-level recent-duplicate check and the display-level adjacent collapse stay in place:

1. Source-level guards remove repeated OCR lines before allocation.
2. Output-level suppression removes a finished translation that repeats the newest displayed translation.
3. Display-level collapse remains a safety net for panels assembled from existing state.

The existing test `a_pending_row_between_equal_translations_keeps_them_separate` will change: the third line is now suppressed by layer 2, so the panel keeps the first translated row and the middle pending row. The test is rewritten to assert that behavior, and a separate display-level test can keep covering adjacent collapse with synthetic entries.

### D8. Filter rendered lines and clean panel entries

Add a shared `filter_rendered_lines(text, previous)` helper in `heuristics.rs`:

1. Start with the identity of `previous` (the last displayed line) or no identity.
2. Split `text` into physical lines, trim each, and skip empty lines.
3. Skip a line whose `identity_key` equals the current last identity; otherwise keep the line's original trimmed text and make its identity the new last identity.
4. Return `None` when no line remains, otherwise the kept lines joined with `\n`.

`fill_line` uses the last displayed line of `newest_visible_translation_except` as `previous`. A `None` result follows the existing duplicate-output removal path. A non-empty result replaces the stored `line.translation` and the translation context with the filtered lines, even when the filter removed only some lines. `on_translation_delta` applies the same filter to the streamed partial.

`panel_content` also rebuilds each entry with `filter_rendered_lines(entry.text(), None)` as a safety net. This cleans a multi-line translation that was stored before the filter, a pending source block with repeated physical lines, or an entry whose duplicate lines differ only by spacing. It does not change the line table or translation context. The existing adjacent-entry collapse then handles an entry that becomes identical to its neighbor.

This is preferable to comparing only whole entry strings, which is what missed the live `A\nA` case, and to display-only hiding, which would leave duplicate lines in the translation context and cache-facing state.

## Risks / Trade-offs

- **A genuine repeat after a pending line is hidden.** This is the chosen behavior: the overlay keeps the older copy and may lag behind the current source until a different finished translation appears. Document it and keep `A → B (ready) → A` visible.
- **Different sources that translate identically are removed.** This is intentional; the user sees one identical row, not two. The removed line is not added to translation context, so later prompts do not treat it as a separate dialogue turn.
- **A translation that intentionally repeats the same physical line is reduced to one line.** The reported failure is exactly this shape, and distinct lines are preserved; the trade-off is accepted.
- **Line identity ignores all whitespace, including word spacing.** A translation pair that differs only by word spacing is treated as one line. This matches the existing OCR-source identity rule and the user-visible duplicate problem; punctuation and case differences still distinguish lines.
- **A lenient cached repeat may be suppressed before display, while a provider repeat shows a placeholder briefly.** → Cache hits run through `fill_line` before `pump_display`; provider results remove the placeholder when they arrive. Document the brief-placeholder case.
- **A duplicate source may be reallocated on later changed frames after removal.** → It hits the cache, is suppressed before display, and does not allocate a panel row. Frame gating and the idle lock still reduce repeated OCR.
- **Normalization hides translation differences that are only whitespace.** → This matches what the overlay renders and the existing adjacent-row rule; case and punctuation differences remain visible.
- **The scan runs on every finished translation and partial.** → At most `history_slots + 1` entries and string comparison of short texts; no measurable impact.
- **A failed line with the same text is not treated as a repeat.** → Failure markers are not translations; the next successful translation follows the normal display rules.

## Migration Plan

No configuration or data migration is required. The behavior applies immediately after upgrade; existing caches remain valid. Rollback is a code revert; no persistent state changes. Tests and documentation are updated in the same change.

## Open Questions

None. The comparison target and the keep-old-copy behavior are fixed by the proposal and the delta spec.
