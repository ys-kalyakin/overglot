# Design

## Context

See `proposal.md` for motivation and the spec delta for the behavior contract.

`Pipeline::handle_in_place` currently receives `Vec<OcrBlock>` directly from OCR. It
checks for a menu grid, merges stacked blocks, reconciles each block by text identity and
overlapping rectangle, and queues translations with the raw block text. The custom
filters, the minimum-length check, and `looks_like_dialogue` are only called from
`Pipeline::handle_text`, so the configured in-place profile filters never run.

The compiled filter list already lives on `Pipeline` and is refreshed on settings
changes. `remove_custom_filter_matches` and `looks_like_dialogue` are existing helpers in
`pipeline/heuristics.rs`; no new dependency or data model is needed.

## Goals / Non-Goals

**Goals:**

- Apply the active profile filters and the dialogue-plausibility rules to each in-place
  block before reconciliation, cache lookup, queueing, and translation.
- Reject whole blocks only: a block that fails a check produces no card and no request.
- Remove rejected blocks from current-frame content, cancel their pending requests, and
  hide through the existing in-place no-text behavior when none remain.
- Keep filtering diagnostics and document the in-place behavior in both guide languages.

**Non-Goals:**

- Applying `min_text_chars` to in-place blocks.
- Changing panel-mode filtering, OCR-level filtering, menu-grid detection, overlay
  rendering, cache keys, profile schema, or translation providers.
- Adding a separate per-block text-check configuration.

## Decisions

### Gate after stacked-block merging

Run the checks after `merge_stacked_ocr_blocks` and before the reconciliation loop.
Merging first keeps one translation unit and one card per subtitle line pair, and lets a
filter remove a plate from either physical line before the request is built. Filtering
before merging would split diagnostics across fragments and could leave a merged block
with text that was never checked as a unit.

Alternative considered: filter raw OCR blocks before merging. Rejected because the
merged unit is what the translation and card are built from, and the two-line case is
the common dialogue shape.

### Keep menu-grid detection on the raw frame

`is_menu_grid` stays before merging and gating. It describes frame layout, not content,
and a filter that empties one label must not make a menu look like ordinary dialogue.
Menu grids continue to hide the in-place card as they do today.

### Reuse the existing filter and plausibility helpers

`handle_in_place` calls `remove_custom_filter_matches` on the trimmed block text, then
`looks_like_dialogue` on the cleaned text. No new text-gate abstraction is introduced:
the same functions already used by the panel path keep regex union semantics and the
plausibility rules consistent, while the panel-only minimum check remains explicit in
`handle_text`.

Alternative considered: one shared three-stage gate with mode flags. Rejected because
the only intended difference is the panel-only minimum, and a flag would hide that
exception rather than document it.

### Skip `min_text_chars` in in-place mode

In-place mode exists to translate menus, HUD labels, and short interface text. The
default minimum of 15 would suppress most of those labels. OCR still applies its own
`min_chars` before the pipeline, and the custom filters plus plausibility rules are the
in-place garbage gates. The exception is recorded in the minimum-length requirement.

Alternatives considered: apply the minimum anyway (breaks the mode's purpose), or add a
second in-place minimum setting (new configuration and migration for a problem the
filters already solve). Both rejected.

### Reuse existing diagnostics

Increment `filter_fragments_removed` for each removed fragment, `filtered_text_ignored`
for each block emptied by filters, and `non_dialogue_ignored` for each plausibility
rejection. Set `last_skip_reason` to `filtered` or `not-dialogue` for the most recent
rejection. No new counters: the existing fields already describe the same decisions and
are exposed in diagnostics.

### Reconcile only accepted blocks

Build the next in-place set from accepted blocks, then let the existing reconciliation
loop cancel and remove entries that are no longer present. A block whose cleaned text
changes is a new entry, so the old card and its pending request are removed by the
existing stale-entry path.

When every block is rejected, cancel pending requests and clear the queue, then call the
existing in-place no-text hide path. Do not reset the hide deadline on repeated
all-rejected frames: the original grace deadline must stand, otherwise continuous OCR
of filtered garbage would keep stale cards alive indefinitely.

### Document the mode difference

Update the EN and RU OCR and overlay pages: custom filters and plausibility apply per
block in in-place mode, while `min_text_chars` remains a panel/dialogue-line threshold.
Mention that OCR `min_chars` still applies and that filters can be used to suppress
valid-looking HUD labels.

## Risks / Trade-offs

- **Newly active filters change existing in-place profiles.** A profile written for
  panel mode may now hide labels the user wanted. → Document the per-block behavior and
  keep invalid patterns non-fatal as today.
- **Plausibility rejects some valid HUD labels.** All-caps labels with digits and few
  letters, such as `AMMO 30`, are treated as HUD codes. → This is the existing dialogue
  heuristic, now applied consistently; users can avoid such labels with capture-region
  tuning, and the trade-off is documented.
- **Short labels can still be lost at OCR level.** The in-place minimum exception does
  not override OCR `min_chars`. → Keep the existing OCR minimum documentation and point
  users to it when a label never appears.
- **All-filtered frames keep the last card briefly.** The existing no-text grace is
  preserved and pending requests are cancelled. → Accept the bounded grace; it prevents
  flicker on a one-frame OCR miss.
- **Diagnostics counters now include in-place rejections.** Existing panel users see
  the same fields with broader meaning. → Document the fields as covering both overlay
  modes.
- **Filtering a merged block can remove one line and leave another.** The new text is a
  different translation unit, so its previous card is replaced. → Expected and covered
  by reconciliation tests.

## Migration Plan

No configuration or cache schema changes. Existing profiles start applying their filters
to in-place blocks immediately after upgrade; cached translations for now-rejected text
remain stored but are never requested. Rolling back is a code revert with no persisted
state to undo. Restarting the application clears any in-place card left from the previous
build.

## Open Questions

None.
