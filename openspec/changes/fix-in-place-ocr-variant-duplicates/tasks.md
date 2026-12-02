# Tasks

## 1. Regression tests

- [x] 1.1 Add a pipeline test where a completed in-place translation is followed by a punctuation-only OCR variant; assert one request, the same card text, and no previous phrase. Verify it fails before the fix and passes after with `cargo test -p overglot-app --test pipeline in_place_ocr_variant`.
- [x] 1.2 Add a pipeline test where an OCR character variant arrives while the first in-place translation is still pending; assert one request and one displayed card. Verify it fails before the fix and passes after with the same test command.
- [x] 1.3 Add a pipeline test where a clearly different line in the same rectangle still requests a second translation and shows the previous phrase. Verify it passes before and after the fix with `cargo test -p overglot-app --test pipeline in_place_distinct`.

## 2. Variant-aware reconciliation

- [x] 2.1 Extend in-place matching in `handle_in_place` to try exact identity, then `phrase_identity`, then `is_jitter` against overlapping old blocks, keeping the old card id and source. Verify the tests from group 1 pass.
- [x] 2.2 Add `Diagnostics::in_place_variants_matched` and increment it for non-exact matches. Verify the pipeline test for the punctuation variant observes one match and no extra translation request.
- [x] 2.3 Confirm the existing in-place previous-phrase, grouped-line, and translation-readiness tests still pass with `cargo test -p overglot-app --test pipeline in_place`.

## 3. Workspace verification

- [x] 3.1 Run `cargo fmt --all --check` and fix any formatting differences.
- [x] 3.2 Run `cargo check --workspace` and resolve errors or warnings introduced by the change.
- [x] 3.3 Run `cargo test --workspace` and confirm the full suite passes.

## Workflow follow-up

- Archive the change after review.
