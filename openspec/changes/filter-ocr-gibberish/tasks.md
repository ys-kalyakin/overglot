# Tasks

## 1. Embedded English lexicon and licensing

- [ ] 1.1 Generate the SCOWL/ESDB size-35 word list, normalize it to lowercase alphabetic tokens, de-duplicate and sort it, and commit it as `crates/overglot-ocr/data/en-35.txt`; verify the file has roughly 40k–45k words, is sorted, and contains `ambulance`, `saboteurs`, `reinforcements`, `Toni`, and `Salvatore`.
- [ ] 1.2 Add `crates/overglot-ocr/data/README.md` with the SCOWL/ESDB release, exact generation command, normalization step, source URL, and license pointer; verify every documented command reproduces the committed file.
- [ ] 1.3 Add the SCOWL/ESDB copyright and source notices to the project's third-party notices, and reference the new data in the README license section; verify the notice names SCOWL/ESDB, the MIT-like terms, and the source URL.

## 2. Lexicon module

- [ ] 2.1 Add `crates/overglot-ocr/src/lexicon.rs` that embeds `data/en-35.txt`, builds a `HashSet` once via `OnceLock`, and exposes case-insensitive lookup; verify unit tests cover known words, unknown words, and lowercasing.
- [ ] 2.2 Implement tokenization, short-token/name allowances, and capped dictionary segmentation for OCR-glued tokens; verify tests for `Watchyourself!`, `TakeSalvatorehome.`, `GetthetruckawavfromtheCasino!`, `Toni? It's JD.`, and single-letter/short interjections.
- [ ] 2.3 Implement the block verdict using coverage, lexical anchors, and shape signals with the initial thresholds from `design.md`; verify tests reject `IFONFSFNTINFI`, `AMRUL ANCE`, `AMRIIIANCE`, `LC9028 IFONFSFNTINFI`, and `LCOOG TAYI`, while preserving `Take out the Sindacco saboteurs!` and `He's makina a run for it!`.
- [ ] 2.4 Add fail-open behavior and one-time warning logging when the embedded lexicon is empty or cannot be initialized, using a test-only empty lexicon; verify the verdict preserves text and the warning path is covered.
- [ ] 2.5 Add debug logging for rejected blocks with coverage, anchor, shape flags, and text; verify a rejection emits the expected fields without logging normal blocks at info level.

## 3. OCR assembly integration

- [ ] 3.1 Invoke the English verdict after the final normalized block is built in `assemble`, before `OcrOutcome::from_text`, and return `OcrOutcome::NoText` on rejection; verify `crates/overglot-ocr/src/text.rs` tests cover the observed garbage and valid dialogue.
- [ ] 3.2 Add block-level regression tests for a two-line subtitle whose second line is a single uncommon word, short numbers/interjections, dialogue punctuation, and Japanese text remaining unaffected; verify all pass.
- [ ] 3.3 Add an application-level pipeline test where an OCR result containing `IFONFSFNTINFI` produces no translation request and no panel entry; verify with `cargo test -p overglot-app`.

## 4. Documentation

- [ ] 4.1 Update `docs/ocr.md` noise filtering with the English lexicon check, its conservative thresholds, fail-open behavior, debug logging, and SCOWL/ESDB provenance/license; verify the documented behavior matches the tests.
- [ ] 4.2 Update `docs/usage.md` troubleshooting with the new garbage suppression behavior and the `RUST_LOG=debug` rejection log; verify the terms match `docs/ocr.md` and the implemented log messages.
- [ ] 4.3 Update `README.md` license and third-party notice links, including the embedded dictionary data; verify the links resolve and the license scope is stated accurately.

## 5. Integration verification

- [ ] 5.1 Run `cargo fmt --all -- --check`, `cargo check --workspace`, and `cargo test --workspace`; verify all pass.
- [ ] 5.2 Run `cargo clippy --workspace --all-targets`; verify no new warnings in the changed crates.
- [ ] 5.3 Run `openspec validate filter-ocr-gibberish --strict`; verify it passes.
- [ ] 5.4 Replay the recorded GTA corpus or run a short live session; verify `IFONF...`, `AMRUL ANCE`, `AMRIIIANCE`, `LC...` strings no longer reach translation, while valid dialogue still does, and record the result in the change notes.

## Workflow follow-up

- Archive the change after review and verification are complete.
- Verify the archived `subtitle-ocr` spec includes the new English lexical plausibility requirements.
