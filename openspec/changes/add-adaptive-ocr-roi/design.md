# Design

## Context

See `proposal.md` for motivation and the two delta specs for the behavior
contract.

The pipeline already builds a downsampled luminance `FrameSignature` for every
captured frame and uses it in `FrameGate::observe_in_band`. The gate compares
the last recognized subtitle band when one exists, otherwise the whole region.
`Pipeline::focus_band` already holds the union of the last recognized blocks
plus one line of margin. OCR still receives the whole captured frame through
`PipelineAction::RunOcr`, and `OcrService` runs one recognition at a time.
`OcrBlock` rectangles are frame-local, and in-place overlay placement uses
those rectangles directly; the original full frame is also used for plate
sampling.

## Goals / Non-Goals

**Goals:**

- Cut the image area passed to PP-OCR detection during dialogue without
  changing the captured region or the configured frame rate.
- Keep recognition complete when text grows, moves, or appears in a new band.
- Keep in-place block positions and focus-band tracking in full-frame
  coordinates.
- Make the behavior observable and reversible through diagnostics.

**Non-Goals:**

- No configuration field, settings UI, or schema migration.
- No change to capture, translation, overlay rendering, or OCR models.
- No per-block caching or translation reuse in this change.
- No guarantee that recognition itself becomes cheaper; the saving is in the
  detector input area.

## Decisions

### 1. Derive changed rows from the existing frame signature

Add `FrameSignature::changed_row_ranges(&self, other, threshold)` returning
merged vertical ranges whose sampled luminance changed by more than the noise
floor used by the gate. A dimension or sampling mismatch returns the whole
frame. `FrameGate::observe_in_band` includes the ranges in `GateObservation`.
The signature already samples about 8k points per frame, so this adds a pass
over that small vector rather than a second image scan.

Alternative: a separate edge/text-likeness pre-pass. Rejected for now because
it needs tuning on real frames and can miss low-contrast text; the change mask
answers the growth case with existing data.

### 2. Build the OCR region from evidence, then a conservative cap

Add a pure `ocr_roi(frame, focus_band, changed_rows) -> Option<PixelRect>`
helper:

- union the focus band and every changed row range;
- pad the changed ranges by `ROI_PADDING_PX` (24 px);
- clamp to the frame;
- expand a short result to `MIN_ROI_HEIGHT` (48 px) around its center;
- return `None` when there is no evidence or when the result covers more than
  `MAX_ROI_FRACTION` (60%) of the frame height.

`None` means "use the full frame". The 60% cap keeps camera motion and large
scene changes on the existing full-frame path. The padding and minimum height
keep ascenders, descenders, and a newly grown line inside the crop.

### 3. Crop in the pipeline, translate blocks back

Add a private `crop_frame(&Frame, PixelRect) -> Result<Frame, FrameError>`
helper in the pipeline. It copies only the selected rows into a new `Frame`
with the same generation and sequence number. The original full frame stays in
`ocr_frame` together with the applied ROI so plate sampling and focus-band
tracking keep using full-frame coordinates.

On an OCR result from a cropped pass, offset every `OcrBlock` rectangle by the
ROI origin before updating `focus_band` or calling `handle_in_place`. Use the
public `OcrBlock::new` constructor with the offset rectangle; no OCR crate
change is needed. The combined text is unaffected.

Alternative: add crop/offset APIs to `overglot-core`. Rejected because the
pipeline already owns the frame lifecycle and the ROI is clamped before the
crop; keeping it private avoids expanding the public core surface.

### 4. Boundary retry, first-pass and periodic full scans

- Every first OCR pass after a reset, region change, or idle-lock release uses
  the full frame.
- While dialogue is active, a full-frame pass is forced at least every
  `FULL_SCAN_INTERVAL_MS` (1000 ms). The interval is tracked in the pipeline
  and updated on every full pass.
- After a cropped pass, if any recognized block touches the crop's top or
  bottom edge within 2 px, discard that result and immediately repeat on the
  stored full frame with the same generation handling. The retry has no ROI,
  so it cannot loop.
- A full pass updates the full-scan timestamp and counts as a full run.

The boundary retry is the safety net for text growth that the luminance mask
did not register. The periodic pass covers text that appeared in a different
band while the old band stayed stable.

### 5. Diagnostics and tests

Add release-visible counters to `PipelineDiagnostics`:

- `ocr_cropped_runs`
- `ocr_full_runs`
- `ocr_crop_edge_retries`
- `ocr_last_roi_height`

Include them in the existing periodic diagnostics log. The existing
`ocr_runs` count remains the total.

Tests cover:

- changed-row merging, including dimension mismatch and sub-threshold noise;
- ROI growth upward and downward, movement, clamping, the 60% cap, and the
  no-evidence full-frame result;
- crop row copy and block offset;
- boundary retry dispatches exactly one full-frame pass and does not loop;
- periodic full scan after the interval;
- in-place block coordinates after a cropped pass;
- diagnostics counters.

The existing OCR fixture corpus remains the recall gate. The active-dialogue
reference scenario is measured before and after with
`scripts/perf-snapshot.sh`; the result goes into both language editions of
`docs/book/*/src/performance.md`.

## Risks / Trade-offs

- **Low-contrast growth is not in the change mask** → the boundary retry
  catches a clipped block and repeats on the full frame; the cost is one extra
  full pass.
- **Camera motion** → most rows change, the 60% cap rejects the crop, and the
  full-frame path runs without a second inference.
- **New text outside the current band** → the periodic full scan bounds the
  delay to about one second; in-place blocks already covered by the focus band
  are not delayed.
- **Recognition cost is unchanged** → the saving is proportional to detector
  input area; expected total OCR improvement is roughly 30–40%, not a
  multiple. The before/after measurement decides whether the defaults stay.
- **Extra frame copy** → the crop copies the selected rows (typically a few
  hundred kilobytes) instead of the whole RGBA frame; this is small compared
  with OCR inference but is included in the measurement.

## Migration Plan

Additive and automatic. No configuration or persisted state changes. To roll
back, make `ocr_roi` return `None` unconditionally; the full-frame path, OCR
contract, and diagnostics remain valid. The change can ship without a settings
toggle because the fallback path is behaviorally identical to the current
pipeline.

## Open Questions

None that change the approach. The margin, minimum height, and 60% cap are
initial values to confirm with the before/after measurement and the fixture
corpus; they can be tuned without changing the specs or task breakdown.
