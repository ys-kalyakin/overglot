# Tasks

## 1. Core content opacity and draw order

- [x] 1.1 Add an optional absolute `previous_alpha` to `InPlaceContent` with a builder and accessor that clamp to `0.0..=1.0`, keeping `None` as "use the style value". Verify with a core unit test covering default, set, and clamped values.
- [x] 1.2 Render current blocks before the previous card in `render_in_place_into` and use the content's previous alpha when present, falling back to `OverlayStyle::previous_alpha`. Verify `cargo test -p overglot-overlay layout` covers the existing opaque-card and semi-transparent-previous tests plus an overlap draw-order test.

## 2. Pipeline transition

- [x] 2.1 Add the fixed in-place transition duration (~240 ms) and an `InPlacePrevious` state holding the text, start rectangle, target rectangle, start time, and linger deadline. Implement an ease-out interpolation of the rectangle and alpha, with tests for progress `0`, `~0.5`, `1`, and a zero-duration fallback.
- [x] 2.2 Make `attach_in_place_previous` return the interpolated frame at `now_ms` instead of the final slot, preserving `linger_ms`, `previous_alpha`, the 8 px gap, and the no-predecessor/zero-linger paths. Verify with pipeline unit tests for the start and end frames.
- [x] 2.3 Emit animation frames from `refresh_in_place` when a transition is active while keeping `in_place_visible_since_ms` unchanged for current content. If the current blocks change mid-transition, wait for the transition to end before emitting the new card; verify no two transitions overlap and no frame is emitted after completion.
- [x] 2.4 Update the existing pipeline tests for the previous phrase, minimum visible time, size hold, and rapid dialogue so they assert continuous intermediate positions and the deferred next line; run `cargo test -p overglot-app --test pipeline in_place` and make every in-place test pass.
- [x] 2.5 Verify expiry and teardown paths clear the transition state: `cargo test -p overglot-app` passes, including the OCR-miss grace, hide, profile switch, and menu-return tests.

## 3. Documentation and workspace verification

- [x] 3.1 Update the in-place previous-phrase notes in `docs/pipeline.md` and `docs/overlay.md` to describe the ~240 ms slide-and-fade, the previous card drawn over the current one, serialized rapid lines, and the unchanged `linger_ms`/`previous_alpha` controls.
- [x] 3.2 Run `cargo fmt --check`, `cargo check --workspace`, and `cargo test --workspace`; all must be clean.
- [ ] 3.3 Smoke-test in-place mode with two consecutive subtitle lines in GTA LCS and confirm the old card slides up smoothly, the new line is revealed underneath, the next line never starts a second slide mid-motion, and no flicker or freeze appears.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived result.
