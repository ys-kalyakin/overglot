# Proposal

## Why

Full-region PP-OCR detection runs on every active dialogue frame. When lines
arrive back-to-back, unchanged-frame and idle skips stop helping, both OCR
threads stay busy, and the app reaches roughly 26% average CPU with ~150%
peaks on a 2560×1440 desktop. The capture region cannot be made smaller because
subtitles may appear at different heights inside it, so the pipeline must find
the text band itself and scan only that part.

## What Changes

- Track per-row luminance changes in the existing downsampled frame signature
  and expose merged changed row ranges.
- Build the OCR input region from the union of the last recognized subtitle
  band and the rows that changed, plus a margin, clamped to the captured frame.
- Crop the frame before OCR and translate returned block rectangles back to
  full-region coordinates.
- Fall back to the full frame when there is no previous band, the crop would
  cover most of the region, the camera changes most of the frame, after a
  reset, and on a periodic full scan.
- Retry on the full frame when a recognized block touches the crop boundary,
  because the text may have been clipped.
- Report cropped, full, and boundary-retry pass counts plus the applied region
  height in release diagnostics.
- Verify recognition completeness with the existing OCR fixture corpus and
  record before/after CPU for the active-dialogue scenario with
  `scripts/perf-snapshot.sh`.
- Update both language editions of the performance guide with the measured
  result.
- Do not add a configuration field; the behavior is automatic.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `subtitle-ocr`: recognition completeness and coordinate behavior when OCR
  runs on a bounded scan region.
- `runtime-performance`: adaptive OCR input region, fallback and retry
  diagnostics, and before/after load evidence.

## Impact

- `crates/overglot-app/src/pipeline/gate.rs`: changed-row ranges in the frame
  signature and gate observation.
- `crates/overglot-app/src/pipeline/state.rs`: OCR region assembly, cropping,
  boundary retry, periodic full scan, and block offsetting.
- `crates/overglot-core/src/frame.rs` and `crates/overglot-core/src/ocr.rs`:
  crop and block-offset helpers if the pipeline cannot express them cleanly.
- `crates/overglot-app/src/runtime/mod.rs`: diagnostics counters and periodic
  log fields.
- `docs/book/en/src/performance.md` and `docs/book/ru/src/performance.md`.
- No new dependencies; capture, translation, overlay, and the configuration
  schema are unchanged.
