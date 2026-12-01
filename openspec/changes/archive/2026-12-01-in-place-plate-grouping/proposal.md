# Proposal

## Why

In-place mode currently merges any two vertically adjacent OCR blocks that overlap
horizontally and sit closer than half a line height. The merge is blind to what the text
is drawn on, so a dialogue box's speaker name and stacked dialogue choices become one
opaque card that covers the gaps between them. In a Persona 4-style dialogue window the
two choice bubbles and the orange name tab are visually separate plates, while the two
lines inside the brown dialogue box belong together. The pipeline needs a grouping rule
that follows the visible background, not just vertical proximity.

## What Changes

- Add the `overlay.in_place_grouping` setting with two values:
  - `nearby` — the current behavior: merge close, horizontally overlapping stacked
    blocks regardless of background.
  - `background` — merge only when the frame pixels show that both blocks and the gap
    between them share one continuous background plate. Separate bubbles, name tabs,
    and text on different plates stay separate cards. Default.
- Detect shared plates in the pipeline from the captured OCR frame: sample the upper and
  lower block interiors and the gap band between them, and merge only when the gap
  matches both interiors and is uniform. When the frame is unavailable, fall back to
  `nearby`.
- Group before per-block filtering, reconciliation, queueing, and translation, so one
  grouped card produces one translation request and one card, as stacked lines do today.
- Store the selected mode per game profile, with the global config value as the fallback
  when a profile does not set it. Apply a change to the running pipeline without a
  restart.
- Expose the chosen mode in the Overlay page's in-place controls, with a short help text
  explaining the difference.
- Record how many candidate pairs background grouping kept separate in the pipeline
  diagnostics so misgrouping is diagnosable.
- Update the EN/RU guide and both READMEs where in-place behavior is described.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `auto-translation-pipeline`: in-place blocks are grouped into display and translation
  units by the selected mode before filtering and queueing; background grouping uses
  frame pixels and has a defined fallback.
- `app-settings`: the Overlay page exposes the line-grouping control, persists it, and
  applies it live.
- `game-profiles`: profiles store `overlay.in_place_grouping` as a per-game override and
  preserve it across switch, duplicate, rename, and restart.

## Impact

- `crates/overglot-settings/src/config.rs`: `InPlaceGrouping` enum, `overlay.in_place_grouping`
  parsing, validation, default, and roundtrip.
- `crates/overglot-settings/src/profile.rs`: optional per-profile field, apply, duplicate,
  and serialization.
- `crates/overglot-app/src/pipeline/state.rs`: retain the OCR frame, plate sampler, change
  `merge_stacked_ocr_blocks` to take the mode, diagnostics counter.
- `crates/overglot-app/src/runtime/mod.rs`: new `PipelineConfig` field.
- `crates/overglot-app/src/settings_ui/overlay.rs` and `crates/overglot-i18n/src/catalog.rs`:
  control and EN/RU labels.
- `crates/overglot-ocr` and `crates/overglot-overlay`: no behavior change; OCR still emits
  per-line blocks and the overlay still draws one card per block rectangle.
- `docs/book/en/src/`, `docs/book/ru/src/`, `README.md`, `README.ru.md`.
- Tests: plate sampler with synthetic frames, both grouping modes, settings and profile
  roundtrips, pipeline in-place grouping.
