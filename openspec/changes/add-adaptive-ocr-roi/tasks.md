# Tasks

## 1. Baseline and changed-row evidence

- [ ] 1.1 Before rebuilding, save the current release binary and record the active-dialogue baseline with `scripts/perf-snapshot.sh --name overglot --duration 30`; verify app, capture, and total CPU plus OCR counters are saved for the same scenario used in 4.1.
- [x] 1.2 Add `FrameSignature::changed_row_ranges` and unit tests for merged adjacent rows, dimension mismatch, and the luminance noise floor.
- [x] 1.3 Include the changed row ranges in `GateObservation` and tests; verify band-based change detection still ignores motion outside the focus band.
- [x] 1.4 Add the pure `ocr_roi` builder and tests for growth upward, growth downward, movement, clamping, the 60% cap, minimum height, and the no-evidence full-frame result.

## 2. Crop and coordinate preservation

- [x] 2.1 Add a private `crop_frame` helper and tests that verify row copying, dimensions, and unchanged generation/sequence.
- [x] 2.2 Offset block rectangles after a cropped recognition pass and add tests proving focus-band and in-place coordinates equal the full-frame result.
- [x] 2.3 Add a fixture-based recall test that runs PP-OCRv6 on a fixture full frame and on its text-band crop, verifying accepted text and block count are unchanged; skip cleanly when models are absent.

## 3. Pipeline integration and safety

- [x] 3.1 Crop the frame in `dispatch_ocr` while keeping the original frame and ROI for plate sampling and focus-band tracking; verify existing pipeline tests still pass.
- [x] 3.2 Repeat a cropped pass on the full frame when a block touches the crop boundary, with a guard that prevents a retry loop; add a test for one retry and no second retry.
- [x] 3.3 Force full-frame passes on first dispatch, reset/lock release, and at least once per second during active dialogue; add tests for the interval and the no-band case.
- [x] 3.4 Add cropped/full/boundary-retry counters and the applied ROI height to diagnostics and the periodic log; add tests for each counter and the logged fields.

## 4. Measurements, documentation, and integration

- [ ] 4.1 Measure the rebuilt active-dialogue scenario with the same command and scene as 1.1; verify the comparison records app, capture, and total CPU.
- [x] 4.2 Run `cargo test -p overglot-ocr --test engine` and the new crop recall test; verify accepted text and block coverage match the pre-change results.
- [ ] 4.3 Update `docs/book/en/src/performance.md` and `docs/book/ru/src/performance.md` with the adaptive region explanation and before/after numbers; verify `scripts/check-docs-parity.sh` and `scripts/build-docs.sh` pass.
- [x] 4.4 Run `cargo fmt --all --check`, `cargo check --workspace`, and `cargo test --workspace`; verify all pass.
- [ ] 4.5 Smoke-test on KDE Plasma Wayland with dense dialogue; verify no clipped or garbage lines appear and that the diagnostics log shows both cropped and full passes.

## Workflow follow-up

- Archive the change after review and verification.
