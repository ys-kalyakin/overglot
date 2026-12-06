# Design

## Context

See `proposal.md` for motivation. OCR currently receives the captured RGBA frame
after cropping and passes it through `overglot-ocr`'s `preprocess`, which only
converts to RGB and optionally upscales. The PP-OCRv6 engine is built once from
global OCR configuration; a profile switch updates `PipelineConfig` live but does
not rebuild the OCR engine. The OCR input frame is also used by the pipeline for
the change gate and the background-plate test, so preprocessing must not replace
that authoritative frame.

## Goals / Non-Goals

**Goals:**

- Let one profile opt into contrast-normalized OCR input without changing any
  other profile or global OCR tuning.
- Keep the disabled path byte-identical and avoid a model reload on toggle or
  profile switch.
- Preserve frame-local block coordinates and the original frame for gate,
  plate, and overlay decisions.
- Keep the change small enough to test with unit tests and one live frame.

**Non-Goals:**

- Automatic per-frame detection of "bad OCR" that silently switches modes.
- Hard thresholding, inversion, CLAHE, or detector-threshold tuning.
- Multiple OCR engines or per-profile models.
- Changes to translation, capture, overlay layout, or cache identity.

## Decisions

### Store a boolean on the profile, not a mode enum

A single `ocr.enhance_contrast` boolean is enough for the observed failure. Modes
such as `auto` or `high` would imply behaviors the pipeline cannot yet evaluate
without another heuristic, and would expand the settings surface. New profiles
copy the global `[ocr].enhance_contrast` default (initially `false`), matching
the existing per-profile text-reveal and static-idle pattern.

Alternative rejected: expose `det_threshold` / `det_box_threshold`. Lowering
thresholds alone produced only fragments (`Your Honor`) and garbled text in the
reproduction; it is not a reliable user-facing fix.

### Apply normalization in the pipeline, not in the OCR engine

`PipelineConfig` gains an `ocr_enhance_contrast` flag sourced from the merged
config. At dispatch, the pipeline builds the OCR input (full frame or cropped
frame), applies `overglot_ocr::enhance_contrast` when enabled, and sends the
result in `PipelineAction::RunOcr`. `self.ocr_frame` keeps the untouched frame
for the plate test. Because the OCR engine is not rebuilt, toggling the setting
or switching profiles is immediate and cheap.

Alternative rejected: add the flag to `PpOcrV6Config`. That would force OCR model
reload (and a pipeline stop) on every profile switch, and would make the OCR
engine own behavior that depends on profile state.

### Grayscale plus autocontrast, not a hard threshold

The reproduced frame reads both lines at ~0.99 confidence after grayscale
autocontrast; a hard threshold also worked but risks erasing thin, anti-aliased,
and CJK strokes on other games. Autocontrast preserves every stroke and only
stretches the observed luminance range. It remains opt-in because it can amplify
noisy backgrounds and create false detections.

Implementation: convert RGBA to luma using the `image` crate, compute the minimum
and maximum luma, stretch to `0..=255`, and write an opaque RGBA frame of the same
dimensions and generation/sequence. If the range is zero, return the original
luma values unchanged. If conversion fails, log a warning and use the raw frame.

### Normalize after cropping

The OCR input is often a text-local crop. Applying the transform after cropping
is cheaper and keeps the contrast stretch focused on subtitle pixels rather than
the whole monitor. Full-frame passes follow the same helper.

### UI placement and persistence

The toggle belongs on the Profiles page next to Adaptive OCR, because it is
profile-owned and game-specific. The settings draft edits the merged
`Config.ocr.enhance_contrast`; the controller writes the value into the active
profile and leaves the global `[ocr]` document as the default for new profiles.
The Advanced OCR card remains global tuning and does not expose this toggle.

## Risks / Trade-offs

- **False positives on patterned backgrounds** → The setting is off by default
  and profile-scoped; help text warns about false detections.
- **Grayscale loses color information** → Only the OCR input is converted; the
  original frame remains authoritative for detection gating, plate classification,
  and display. The opt-in scope limits exposure.
- **Extra CPU on enabled profiles** → The transform is a single pass over the OCR
  crop and runs only when enabled; it is small compared with PP-OCR inference.
- **Old profiles do not inherit a later global change** → Same behavior as other
  profile-owned defaults; new profiles copy the current global value.
- **A future model or fixture may behave differently** → The unit test covers the
  luminance stretch and the live verification uses the reproduced two-line frame;
  the setting can be disabled without rebuilding.

## Migration Plan

Existing profile files lack `[ocr].enhance_contrast` and load as `false` with no
migration step. The global config defaults to `false`; saving a profile writes
the key only when enabled. Rolling back consists of disabling the profile toggle;
the raw path is unchanged.

## Open Questions

None.
