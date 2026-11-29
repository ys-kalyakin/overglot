# Tasks

## 1. Decoder and output hygiene

- [x] 1.1 Add a bounded fixed-point `decode_html_entities` to `crates/overglot-translation/src/hygiene.rs` supporting `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`, `&nbsp;`, the typographic names from the design, and `&#NN;`/`&#xHH;`; unknown or malformed references stay unchanged. Verify with unit tests for named, numeric, unknown, lone-`&`, and nested (`&amp;lt;`) inputs.
- [x] 1.2 Decode references in `clean_output` before the wrapper/label/quote stripping loop so an escaped `<subtitle>` echo is still stripped. Verify with `crates/overglot-translation/tests/hygiene.rs` cases covering escaped angle brackets, ampersand/quotes, and an escaped subtitle wrapper.
- [x] 1.3 Decode complete references in `visible_partial_translation` and withhold a trailing incomplete reference (`&`, `&g`, `&#3`, `&#x2`) until it completes, keeping the existing `</subtitle>` hiding intact. Verify with unit tests for a complete partial, a split reference across deltas, and unchanged plain text.
- [x] 1.4 Update the output-hygiene list in `docs/translation.md` to name reference decoding and partial withholding. Verify the documented behavior matches the tests from 1.1–1.3.

## 2. Cached translation normalization

- [x] 2.1 Normalize cached text with `decode_html_entities` at both cache-hit paths in `crates/overglot-app/src/pipeline/state.rs` (`request_translation` and `pump_translations`). Verify with a pipeline test that seeds the cache with an entity-laden translation and asserts the decoded text reaches the panel without a provider request.
- [x] 2.2 Note in `docs/translation.md` that cache hits written before this change are normalized when served. Verify against the pipeline test from 2.1.

## 3. Integration verification

- [x] 3.1 Run `cargo fmt --check`, `cargo check --workspace`, and `cargo test --workspace`; confirm all pass with no new warnings.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
