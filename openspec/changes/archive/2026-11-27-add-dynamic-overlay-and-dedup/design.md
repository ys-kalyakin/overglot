# Design

## Context

See `proposal.md` for the motivation and the delta specs for the behavior contract.

The current overlay pipeline is deliberately fixed-size:

- `PanelLayout::new` always allocates `history_slots + 1` slots.
- `TextRenderer::render_panel` renders every entry into that fixed pixmap.
- `backend.rs` computes a `FixedPanel` once and never calls `set_size` or
  `set_margin` again.
- `placement::place` chooses a side and position from the fixed maximum height.

The adjacent duplicate rows come from two separate boundaries:

1. `Pipeline::handle_text` treats a shorter OCR result as jitter only within the
   existing edit-distance or similarity tolerance. When OCR drops a longer
   suffix, the shorter variant becomes a new line, gets confirmed after the
   settle timer, and is translated next to the original.
2. `Pipeline::panel_content` renders every visible line without checking whether
   two adjacent rows would display the same text. Different source variants can
   therefore produce two identical translated rows even when the source-level
   duplicate rules did not match them.

Short OCR fragments have a similar path: they are not filtered before line
creation, so they can be translated and shown even though they are not credible
subtitle content.

## Goals / Non-Goals

**Goals:**

- Make the panel height follow the populated dialogue slots and their rendered
  text lines while retaining the configured maximum and a stable region-facing
  edge.
- Make surface resizing deterministic: one geometry change per slot-count
  change, no surface recreation, no side flip during growth.
- Filter short recognized source text before it reaches the line table,
  translation scheduler, or overlay.
- Guarantee that adjacent rows with identical rendered text are not shown twice.
- Keep the change backward compatible with existing configuration and cached
  translations.

**Non-Goals:**

- Changing the OCR engine, its detection thresholds, or same-pass duplicate-box
  rules. Duplicates that survive OCR are handled at the line and panel layers.
- Rendering empty per-slot line capacity. The panel uses the actual rendered
  line count of each slot (capped by `slot_lines`) so a one-line translation does
  not leave a blank second line and a trailing gap below it.
- Semantic duplicate detection or translation-quality changes.
- Hiding legitimate non-adjacent repeats; only adjacent rendered rows are
  collapsed by the panel rule.
- Multi-monitor or fractional-scale work outside the existing scope.

## Decisions

### D1. Compute a content-aware `PanelLayout` while retaining a maximum layout

`PanelLayout::new` remains the maximum layout used for placement. It reserves
`slot_lines` for every potential slot so the anchor side is stable. Add
`with_slots` for a uniform slot count and `with_slot_lines` for the actual
rendered lines of each populated slot:

```text
line_height = font_size * 1.25
slot_gap    = font_size * 0.3
height      = 2 * padding
              + sum(max(1, slot_lines_i) * line_height)
              + slot_gap * (populated_slots - 1)
```

`with_slot_lines` clamps a blank slot to one reserved line and rejects a slot
that would need more than `slot_lines` lines. There is no trailing slot gap and
no unused line capacity below the last rendered line.

`TextRenderer::render_panel` shapes every visible entry first, records its
actual line count, builds `PanelLayout::with_slot_lines`, and then rasterizes
the buffers at the resulting slot tops. The newest entry always maps to the
bottom slot. `RenderedOverlay` therefore reports the compact height for the
current content, and `RenderedOverlay.lines` still reports the largest number of
text lines in a slot.

Alternatives considered:

- **Reserve `slot_lines` for every slot.** This was the first iteration and
  produced the reported large empty area below the bottom line. The user
  explicitly rejected that visual result.
- **Keep the surface fixed and draw only a content-sized background.** This is
  cheap but does not resize the actual layer surface and leaves a larger
  click-through rectangle over the game. Rejected because the requested
  behavior is a growing window.

### D2. Choose the side from the maximum height, anchor the actual height to the region

Placement is split into an anchor decision and a per-panel rectangle:

1. `anchor(output, avoid, width, max_height, style)` tries the preferred side
   using the maximum panel height and returns the chosen side, horizontal
   position, and region-facing edge. This preserves the existing fallback and
   error behavior.
2. `anchored_rect(output, avoid, anchor, width, actual_height)` derives the
   vertical position from the chosen side:
   - `below`: top edge is `avoid.bottom() + gap`; the panel grows downward.
   - `above`: bottom edge is `avoid.y() - gap`; the panel grows upward.
3. The actual rectangle is validated against output bounds and `avoid`.

`place` can be expressed as `anchored_rect(..., max_height)` so existing
placement tests keep their meaning. New tests cover one-slot and two-slot panels
growing from the same anchor and horizontal clamping.

Because the side is chosen from the maximum height, a panel cannot fit below
while small and jump above when it grows. If the maximum panel does not fit on
either side, the existing placement error behavior remains: report the error and
keep the overlay hidden.

### D3. Resize the layer surface only when the populated slot count changes

The backend replaces `FixedPanel` with geometry that stores:

- the integer scale and scaled style,
- the fixed logical width and buffer scale,
- the maximum physical/logical height for validation,
- the placement anchor from D2,
- the current logical size and placed rectangle.

On `show`:

1. Render the panel with its actual slot count.
2. Compute the logical height and the anchored rectangle.
3. If this is the first show, create the layer surface and set size, margin,
   input region, and commit.
4. If the geometry changed, call `set_size` and `set_margin`, commit, mark the
   surface as unconfigured, and wait for the compositor's configure event before
   attaching the new buffer.
5. If the geometry is unchanged and the surface is configured, attach the new
   buffer immediately as today.

`configure` stores the configured flag and draws the latest prepared panel, so a
burst of content updates during a resize coalesces into one draw. `draw` uses the
rendered dimensions rather than the fixed maximum. `hide` attaches a transparent
buffer at the current (not maximum) size; the next show resizes if needed.
Surface creation, destruction, input transparency, negative exclusive zone, and
the overlay layer are unchanged.

### D4. Apply the minimum text length at the pipeline boundary

Add `pipeline.min_text_chars` to `overglot-settings::PipelineConfig`:

- default `15`, range `0..=100`, `0` disables the filter;
- missing values in existing config files use the default;
- the value is copied into the app pipeline config and can change live.

In `handle_text`, after trimming:

1. Empty text keeps the existing `handle_no_text` path.
2. Text whose `chars().count()` is below the threshold increments
   `short_text_ignored`, sets `last_skip_reason = "short"`, and follows the
   absent-source/linger path without creating or updating a line.
3. Otherwise the existing same-text, growth, jitter, duplicate, and new-line
   rules run unchanged.

Applying the filter here rather than in `overglot-ocr` keeps the per-detection
`ocr.min_chars` semantics intact for multi-line subtitles and avoids a second
engine-level threshold. Applying it before line creation means short fragments
do not consume translation requests, cache entries, or history slots.

Characters are counted as Unicode scalar values after trimming, matching the
existing `min_chars` convention. The setting is not part of the translation
cache key because it does not change how a given source is translated.

### D5. Suppress truncated OCR variants before line allocation

After the existing same-text, growth, and jitter checks, add a truncation check:

- Normalize both strings by trimming and collapsing whitespace.
- If the incoming text is a prefix of the newest line's source and is shorter,
  treat it as OCR jitter. Keep the longer source, refresh the line's last-changed
  time, increment `truncated_variants_suppressed`, set
  `last_skip_reason = "truncated"`, and do not allocate a slot or request.

This handles the common adjacent-duplicate case where OCR repeatedly drops the
end of a line. The check is intentionally narrow (prefix only) so a genuinely
different shorter line still becomes a new subtitle. Existing similarity-based
jitter continues to handle substitutions and small edits.

### D6. Collapse adjacent identical rendered rows in the panel builder

`panel_content` builds entries from oldest to newest, but the duplicate check is
easier from newest to oldest because the newest row wins:

1. Iterate `visible` newest to oldest.
2. Determine the text that would be rendered for each line:
   - ready: translation;
   - failed: the error marker;
   - pending with `placeholder = source`: source text;
   - pending with `dots` or `none`: a placeholder marker that must not be
     deduplicated against other placeholder rows.
3. Normalize meaningful text (trim and collapse whitespace). If it equals the
   immediately newer kept meaningful row, skip the older row.
4. Reverse the kept rows to restore oldest-to-newest order.

Placeholder markers reset the comparison so two dots placeholders keep their
reserved slots. The panel height naturally reflects the collapsed rows because
it is derived from the built `PanelContent`.

This is a display guarantee, not a replacement for source-level suppression:
translation rows can legitimately be identical even when their sources differ,
and the panel must not show them as two adjacent copies. The line table and
translation context are not mutated, so eviction, late results, and context
ordering continue to work.

Alternatives considered:

- **Only fix `is_jitter` and trust the pipeline.** Different sources can still
  translate to identical text; a display-level guard is required for the user's
  reported symptom.
- **Delete duplicate lines from the visible history.** This changes capacity,
  eviction timing, and context behavior more than necessary. The panel-level
  filter is local and reversible.

### D7. Diagnostics and settings exposure

Add `short_text_ignored` and `truncated_variants_suppressed` to pipeline
diagnostics and extend `last_skip_reason` with `short` and `truncated`. The
settings UI adds a `0..=100` slider labeled for the minimum recognized-text
length, with help text explaining that a higher value filters OCR noise but can
hide legitimate short lines.

The existing `Filtering diagnostics` requirement is modified so the new
counters are part of the observable contract.

## Risks / Trade-offs

- **A legitimate subtitle shorter than 15 characters is hidden by default.** →
  The setting is visible and configurable; set it to 0 or a lower value. The UI
  and troubleshooting docs state the trade-off explicitly.
- **A truncated but genuinely new line is mistaken for jitter.** → Only a strict
  prefix of the newest line is treated this way; a different shorter line still
  becomes a new subtitle. The source and translation can recover through a later
  growth or new line.
- **Panel height changes can distract during rapid dialogue.** → Growth is
  limited to populated slots, the anchor edge and side stay fixed, and updates
  coalesce until the compositor configures the new size.
- **A maximum panel that does not fit on either side hides the overlay.** → This
  matches the existing placement contract; users can reduce history slots, font
  size, or width, or move the region.
- **Adjacent identical translations from different sources lose one row.** → The
  newest row is kept and the source line remains in the line table for context;
  only the duplicate visual row is omitted.
- **A resize before configure can briefly show the previous buffer.** → The
  compositor already has a configured buffer; the new buffer is attached in the
  configure handler, which is the same ordering used today for the first frame.
- **Existing pipeline tests use short Japanese lines.** → Set `min_text_chars`
  to 0 in the test harness and add dedicated tests for the new default behavior.

## Migration Plan

No configuration migration is required. Existing files without
`pipeline.min_text_chars` load with 15. Existing cache entries stay valid.
Rollback is a code revert; no persistent state is rewritten. Users who prefer
the old behavior can set the threshold to 0 manually after upgrading.

## Open Questions

None.
