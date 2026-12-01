# Design

## Context

See `proposal.md` for the motivation and the two specs for the required behavior.
Current in-place grouping is a free function in
`crates/overglot-app/src/pipeline/state.rs` (`merge_stacked_ocr_blocks`, backed by
`rects_stack`) that sees only `OcrBlock` rectangles. It runs before per-block filtering
and translation, so its output is the translation unit.

The OCR result does not carry its frame, but `Frame` holds `rgba: Arc<[u8]>` and cloning
it is an atomic increment. The OCR engine already normalizes block rectangles back to
captured-frame pixels, so a retained frame can be sampled with block rectangles
directly. The OCR engine, its upscaling, and the overlay renderer stay untouched.

`OverlayConfig` is global, but the grouping behavior is game-specific and belongs with
the other profile overrides (overlay mode is already per profile). Profiles serialize
an optional `[overlay]` block; a missing field falls back to the global value.

## Goals / Non-Goals

**Goals:**

- Keep the existing merge rule available as `nearby` and add a `background` rule that
  separates name tabs and independent choice bubbles while merging lines on one plate.
- Make the mode selectable per profile and switchable at runtime without reloading OCR.
- Keep behavior deterministic and testable without real captures, via synthetic frames.
- Degrade to the old behavior when no frame is available.

**Non-Goals:**

- Changing OCR block geometry or the overlay card renderer.
- Semantic text heuristics (sentence completeness, label length) for grouping.
- Separating a speaker name that is drawn on the same plate as the dialogue text.
- Grouping across horizontal gaps or reordering blocks.
- Hysteresis or debouncing for animated backgrounds; this change stays per-frame.

## Decisions

### D1: Pixel analysis in the pipeline, not the OCR engine

The grouping decision needs the frame, the mode, and profile context. OCR assembly is
global and frame-agnostic, and the OCR engine is loaded once from global settings.
Keeping grouping in `handle_in_place` lets the mode change live and keeps the OCR crate
stable. Alternative: pass a sampler into `assemble` — rejected because it would put
profile behavior into the global OCR engine and change all OCR consumers.

### D2: Retain the OCR frame by generation

Add `ocr_frame: Option<Frame>` to `Pipeline`; `dispatch_ocr` stores
`frame.clone()` before moving the frame into `PipelineAction::RunOcr`, and
`on_ocr_result` takes it only after the generation check. A stale result therefore
cannot read a newer frame, and the field is cleared on reset. Alternative: extend the
`OcrResult` event with the frame — rejected because it duplicates lifetime management
already present in the pipeline.

### D3: One grouping enum in core, one config key

Define `InPlaceGrouping { Nearby, Background }` next to `OverlayMode` in
`crates/overglot-core/src/overlay.rs`, with `as_str` values `nearby` / `background` and
lowercase serde. Add `OverlayConfig::in_place_grouping` (global default `Background`),
`RawOverlay::in_place_grouping`, and warning-based parsing. `PipelineConfig` carries the
effective value.

Why core: `OverlayMode` is already shared vocabulary between settings, overlay, and the
pipeline; keeping the new enum beside it avoids an app-to-settings type dependency.

### D4: Candidate geometry stays, pixel test gates it

`merge_stacked_ocr_blocks` keeps its greedy top-down loop and `rects_stack` candidate
rule. For each candidate:

```
if grouping == Nearby or frame is None:
    merge                      # current behavior
else:
    merge only if same_plate(frame, upper_rect, lower_rect)
    else count in_place_group_splits, keep separate
```

`same_plate`:

1. Intersect the horizontal ranges; the band is
   `y in [upper.bottom, lower.top)` and the shared x range.
2. If the vertical gap is 0, treat it as one plate (touching blocks). If any region
   falls outside the frame or has no pixels, fall back to `nearby` for that pair.
3. Sample each block interior and the band with a stride chosen so each region
   contributes at most ~4096 samples.
4. Take the per-channel median of each region and the share of band pixels within the
   color tolerance of the band median.
5. Return true only when the band is uniform (share >= 0.8) and its median is within
   tolerance (24 per channel) of both interior medians.

The gap band is the discriminator: two white bubbles have dark gap pixels, the orange
name tab has a non-uniform band, and a dialogue box has the same brown in both interiors
and the band. Using the median makes glyph pixels and a thin border a minority.

Calibration constants live in one small struct so tests can adjust them if a real
capture needs it; the defaults are deliberately conservative (ambiguous gaps stay
separate).

### D5: Grouping order and translation identity

Grouping stays before `is_menu_grid`'s consumer path, filtering, reconciliation, and
queueing, exactly where the current merge is. The grouped block's text is the joined
lines and its rectangle is the union, so reconciliation by text and overlap and cache
identity continue to work without changes. `is_menu_grid` still inspects raw blocks
before grouping.

### D6: Per-profile storage follows overlay positioning

`Profile` gains `in_place_grouping: Option<InPlaceGrouping>`; `None` means "use the
global value", mirroring `position: Option<OverlayPosition>`. `Profile::apply_to` applies
it only when `Some`. `ProfileOverlayDoc` writes it when set and writes no block when only
panel defaults are present. The profile version is not bumped: the field is optional and
older files parse as `None`. An invalid value warns and stores `Background`, matching
the settings contract; the global default is also `Background`.

### D7: Settings control and diagnostics

Add a card in the in-place controls after the previous-phrase card, using the existing
`theme::segmented` widget and four i18n keys. The selected value edits the draft config;
the existing profile save flow persists it. Add
`Diagnostics::in_place_group_splits: u64`, incremented once per candidate pair rejected
by the pixel test, and log it at debug level with the sampled colors when diagnostics
are read.

## Risks / Trade-offs

- [Animated or translucent background] The gap band changes between frames, so grouping
  can alternate and cause extra translation requests → Use the conservative uniformity
  share, keep `nearby` as a fallback mode, and expose the split counter; add hysteresis
  later only if real captures show flapping.
- [Gradient or textured plate] A gradient fails the uniformity test and splits a
  legitimate two-line block → The user can select `nearby`; the defaults are tuned so
  solid plates (the common case) win, and tests pin the tolerance.
- [Name on the same plate] Pixels cannot separate a name drawn in the dialogue box →
  Documented limitation; the mode still improves the distinct-tab case.
- [Sampling cost] Four regions per candidate pair at up to ~4096 samples each is small
  compared with OCR, but a frame full of blocks could add many candidates → The greedy
  loop only tests pairs that already pass the cheap geometric rule.
- [Default change] Existing profiles without the key move from `nearby` to `background`
  after upgrade → State it in the guide and README; selecting `nearby` restores the old
  behavior without migration.

## Migration Plan

1. Ship the config key with default `background`; `Config::load` warns and falls back on
   an unknown value.
2. Profiles without `overlay.in_place_grouping` parse as `None` and use the global
   value; saving a profile after editing the control writes the key.
3. Rollback: an older build ignores the unknown profile key and, because the config
   loader ignores unknown keys in `RawOverlay`, still loads the configuration; users who
   want the old grouping select `nearby` before downgrading.
4. No data migration or version bump is required.

## Open Questions

None. Threshold values are calibrated during implementation against synthetic and real
captures without changing the specs or the approach.
