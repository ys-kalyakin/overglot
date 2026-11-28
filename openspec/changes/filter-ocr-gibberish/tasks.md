# Tasks

## 1. Lexicon acquisition, embedding, and licensing

- [x] 1.1 Generate the normalized SCOWL/ESDB size-35 word list from the pinned upstream tag `rel-2026.02.25` and record its byte size and SHA-256 for the manifest; verify regeneration reproduces the recorded hash, the list has roughly 38k–40k sorted words, and contains `ambulance`, `saboteurs`, and `reinforcements` (`Toni`/`Salvatore` are preserved by the title-case-name allowance, not the lexicon).
- [x] 1.2 Add `crates/overglot-ocr/data/lexicon.toml` and `scripts/fetch-lexicon.sh` to generate the list from the pinned upstream tag, verify size and SHA-256, atomically install `data/en-35.txt`, and skip a file whose hash already matches; verify the script is idempotent and rejects a hash mismatch with a local fixture manifest.
- [x] 1.3 Add `crates/overglot-ocr/build.rs` to copy and verify the fetched list into `OUT_DIR`, write an empty fallback with `cargo:warning` when it is absent or invalid, and fail when `OVERGLOT_REQUIRE_LEXICON=1`; verify present, absent, invalid-hash, and required-build paths.
- [x] 1.4 Gitignore the generated `data/en-35.txt` and add `data/README.md` with the SCOWL/ESDB release, generation command, normalization step, asset URL, SHA-256, and license pointer; verify a clean checkout can fetch and reproduce the list from the documented commands.
- [x] 1.5 Add the SCOWL/ESDB copyright and source notices to the project's third-party notices and to the distributed list asset/app license page; verify the notice names SCOWL/ESDB, the MIT-like terms, and the source URL.
- [x] 1.6 Add or update the release CI workflow to run `scripts/fetch-lexicon.sh`, cache the list by SHA-256, and set `OVERGLOT_REQUIRE_LEXICON=1`; verify the workflow configuration or documented clean-build command succeeds.

## 2. Lexicon module

- [x] 2.1 Add `crates/overglot-ocr/src/lexicon.rs` that embeds the generated `OUT_DIR` list, builds a `HashSet` once via `OnceLock`, and exposes case-insensitive lookup; verify unit tests cover known words, unknown words, and lowercasing.
- [x] 2.2 Implement tokenization, short-token/name allowances, and capped dictionary segmentation for OCR-glued tokens; verify tests for `Watchyourself!`, `TakeSalvatorehome.`, `GetthetruckawavfromtheCasino!`, `Toni? It's JD.`, and single-letter/short interjections.
- [x] 2.3 Implement the block verdict using coverage, lexical anchors, and shape signals with the initial thresholds from `design.md`; verify tests reject `IFONFSFNTINFI`, `AMRUL ANCE`, `AMRIIIANCE`, `LC9028 IFONFSFNTINFI`, and `LCOOG TAYI`, while preserving `Take out the Sindacco saboteurs!` and `He's makina a run for it!`.
- [x] 2.4 Add fail-open behavior and one-time warning logging when the embedded lexicon is empty or cannot be initialized, using a test-only empty lexicon; verify the verdict preserves text and the warning path is covered.
- [x] 2.5 Add debug logging for rejected blocks with coverage, anchor, shape flags, and text; verify a rejection emits the expected fields without logging normal blocks at info level.

## 3. OCR assembly integration

- [x] 3.1 Invoke the English verdict after the final normalized block is built in `assemble`, before `OcrOutcome::from_text`, and return `OcrOutcome::NoText` on rejection; verify `crates/overglot-ocr/src/text.rs` tests cover the observed garbage and valid dialogue.
- [x] 3.2 Add block-level regression tests for a two-line subtitle whose second line is a single uncommon word, short numbers/interjections, dialogue punctuation, and Japanese text remaining unaffected; verify all pass.
- [x] 3.3 Add an application-level pipeline test where an OCR result containing `IFONFSFNTINFI` produces no translation request and no panel entry; verify with `cargo test -p overglot-app`.

## 4. Documentation

- [x] 4.1 Update `docs/ocr.md` noise filtering with the English lexicon check, its conservative thresholds, fail-open behavior, debug logging, and SCOWL/ESDB provenance/license; verify the documented behavior matches the tests.
- [x] 4.2 Update `docs/usage.md` troubleshooting with the new garbage suppression behavior and the `RUST_LOG=debug` rejection log; verify the terms match `docs/ocr.md` and the implemented log messages.
- [x] 4.3 Update `README.md` license and third-party notice links, including the embedded dictionary data; verify the links resolve and the license scope is stated accurately.
- [x] 4.4 Document `scripts/fetch-lexicon.sh`, the pinned asset manifest, `OVERGLOT_REQUIRE_LEXICON`, offline/vendored builds, and the CI fetch step in `README.md` and `packaging/README.md`; verify the documented commands work from a clean checkout.

## 5. Integration verification

- [x] 5.1 Run `cargo fmt --all -- --check`, `cargo check --workspace`, and `cargo test --workspace`; verify all pass.
- [x] 5.2 Run `cargo clippy --workspace --all-targets`; verify no new warnings in the changed crates.
- [x] 5.3 Run `openspec validate filter-ocr-gibberish --strict`; verify it passes.
- [x] 5.4 From a clean checkout, run `scripts/fetch-lexicon.sh`, build with `OVERGLOT_REQUIRE_LEXICON=1`, and verify the lexicon is embedded; also build without the list and verify the warning plus fail-open filter behavior.
- [x] 5.5 Replay the recorded GTA corpus or run a short live session; verify `IFONF...`, `AMRUL ANCE`, `AMRIIIANCE`, `LC...` strings no longer reach translation, while valid dialogue still does, and record the result in the change notes.

## Workflow follow-up

- Archive the change after review and verification are complete.
- Verify the archived `subtitle-ocr` spec includes the new English lexical plausibility requirements.
