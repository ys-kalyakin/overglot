# Design

## Context

See `proposal.md` for motivation. The current OCR path is:

`PpOcrV6Engine::recognize` → `TextLine` boxes → `assemble` in `crates/overglot-ocr/src/text.rs`.

`assemble` applies confidence and minimum-length filters, infers the language, runs the per-line character/script/repetition check `is_plausible_line`, deduplicates, joins lines in reading order, normalizes NFKC and whitespace, and returns `OcrOutcome::Text` or `NoText`. It has no word-level model of English. `OcrOutcome` has no statistics payload, and the pipeline only sees text or no-text.

Live sessions produced these English blocks:

- `IFONFSFNTINFI`, `FONFCFNTINFI`, `LFONFSFNTINFI`
- `AMRUL ANCE`, `AMRIIIANCE`, `AMRIIIANCF`
- `LC9028 IFONFSFNTINFI`, `LC9673 FRFFWAY`, `LCOOG TAYI`

All pass the existing character filter. The active source language is English, so the filter can be English-specific.

## Goals / Non-Goals

**Goals:**

- Reject obvious English gibberish before translation without dropping valid dialogue.
- Keep the filter local, deterministic, fast, and offline at runtime.
- Embed the English lexicon at build time from a pinned, checksum-verified list; no runtime download or runtime network access.
- Keep the change inside OCR behavior, build tooling, and documentation; no settings migration.
- Make rejections observable through debug logs for tuning.

**Non-Goals:**

- Reject all non-dialogue text. Correctly recognized `AMBULANCE`, menu labels, and stream chat remain out of scope.
- Add a runtime dictionary manager or a language-pack UI.
- Add Japanese lexical filtering; Japanese needs a tokenizer or a separate n-gram model.
- Change OCR confidence, detection thresholds, capture region, translation prompts, or overlay rendering.

## Decisions

### D1. Embed SCOWL/ESDB size 35 at build time instead of wordfreq

The filter needs a list of credible English words, not precise frequencies. SCOWL/ESDB size 35 provides 43,735 words, including inflections and common proper names, under an MIT-like license. The generated list is about 384 KB plain text. It is fetched at build time and embedded in the binary, so the runtime remains offline.

A prototype over 493 unique lines from the live translation cache rejected all 27 observed garbage/world-text blocks and preserved the valid dialogue. The list contains `ambulance`, `saboteurs`, `reinforcements`, `Toni`, and `Salvatore`, so inflected dialogue is covered.

Alternatives:

- **wordfreq top-10k**: frequency-ranked and smaller (~76 KB), but the model files are CC BY-SA 4.0. That adds attribution and share-alike obligations for a project licensed MIT OR Apache-2.0. Rejected for license complexity.
- **Runtime dictionary download**: deferred. English is small enough to embed, works offline, and avoids a first-run dependency.
- **Character n-gram model**: smaller in theory but needs separate corpus licensing and tuning, and is harder to explain and test.

### D2. Evaluate the assembled English block, not each word

The filter runs after `assemble` has joined and normalized the block, immediately before `OcrOutcome::from_text`. It evaluates the whole subtitle block so a valid two-line subtitle whose second line is a single uncommon word (`saboteurs!`) is not rejected. Existing per-line character filters remain unchanged and continue to run earlier.

Only `Language::En` is checked. Japanese text keeps the existing behavior.

### D3. Use a conservative multi-signal verdict

For each English block:

1. Split on non-alphabetic characters into tokens.
2. Treat tokens of length 1–3 as short content and do not require a lexicon hit.
3. For longer tokens, mark a token known when it is in the lexicon, is a title-case name, or can be segmented into lexicon words covering at least 80% of its characters. The segmentation DP allows segments of length 3 or more, plus `a` and `i`, and is capped at 40 characters per token.
4. Compute `coverage` as known characters divided by characters in tokens of length 4 or more. With no long tokens, coverage is 1.0.
5. Compute `has_anchor`: a known word, a title-case name, or a common function word (`the`, `you`, `to`, `is`, `and`, `for`, `not`, `that`, `this`, etc.) appears anywhere in the block, including inside OCR-glued tokens.
6. Compute `shape_bad`: a long token has a consonant run of 5 or more, no vowel, a vowel run of 3 or more, or 3+ identical consecutive letters.

Initial rejection rules:

```text
no long tokens                                      -> keep
coverage < 0.30 and no anchor                       -> reject
coverage < 0.55 and no anchor and shape_bad         -> reject
every long token is shape_bad and no anchor         -> reject
otherwise                                           -> keep
```

The thresholds are constants in the OCR crate and are covered by tests; they are not user settings. The rules are deliberately AND-heavy: low coverage alone is not enough to reject, and a single anchor protects a line with an otherwise unknown word.

Examples from the live corpus:

| Block | Coverage | Anchor | Verdict |
|---|---:|---|---|
| `IFONFSFNTINFI` | 0.23 | no | reject |
| `AMRUL ANCE` | 0.00 | no | reject |
| `AMRIIIANCE` | 0.30 | no | reject |
| `LC9673 FRFFWAY` | 0.43 | no | reject |
| `Take out the Sindacco saboteurs!` | ~0.7 | `the`, `out` | keep |
| `He's makina a run for it!` | low | `a`, `for`, `it` | keep |
| `TakeSalvatorehome.` | low | segmented words | keep |

### D4. Fetch a pinned list at build time and embed it

The normalized list is generated once from SCOWL/ESDB release `rel-2026.02.25` with:

```sh
./scowl --db scowl.db word-list 35 A 1
```

then split into alphabetic tokens, lowercased, de-duplicated, and sorted. It is published as a pinned release asset, for example `lexicon-v1/en-35.txt`, together with its SHA-256 and the SCOWL notice. The normalized file is not committed to the repository.

`crates/overglot-ocr/data/lexicon.toml` records the asset URL, byte size, SHA-256, SCOWL version, and license. `scripts/fetch-lexicon.sh` downloads to a temporary file, verifies size and SHA-256, and atomically replaces `data/en-35.txt`. The script is idempotent and skips a file whose hash already matches. The generated file is gitignored.

`build.rs` copies the verified list into `OUT_DIR`. If the file is absent, empty, or does not match the manifest, it writes an empty fallback and emits a `cargo:warning`. Release CI runs the fetch script before the build and sets `OVERGLOT_REQUIRE_LEXICON=1`; with that flag, a missing or invalid list fails the build instead of shipping a disabled filter. CI caches the file by SHA.

The lexicon module uses `include_str!(concat!(env!("OUT_DIR"), "/en-35.txt"))` and a `OnceLock` to build a `HashSet<&'static str>` on first use. A 43k-word set is a few megabytes of memory and takes milliseconds to build; this is negligible against OCR inference. A missing or empty embedded list fails open with one warning. `data/README.md` records the exact generation command, release, source URL, asset URL, hash, normalization step, and license pointer.

Downloading inside `build.rs` was rejected: it makes `cargo build` non-hermetic, fails offline and distribution-package builds, and repeats network work for every clean target directory. The fetch script is a pre-build/CI step, so normal builds only read a local file.

Alternatives:

- **Commit the generated file to the repository**: simplest and fully offline, but adds a 384 KB generated blob; rejected at the user's request.
- **Let `build.rs` download directly**: convenient but non-hermetic and fragile for packaging; rejected.
- **Separate lexicon crate**: Cargo would handle download and caching, but adds a release cycle and another published package.
- Sorted static array plus binary search: lower memory, but segmentation performs many lookups per frame; the hash set is simpler and fast enough.
- Build-time perfect hash: removes startup cost but adds a build dependency and complexity.

### D5. No new diagnostics API

A rejection logs at debug level with the block, coverage, anchor, and shape flags. The pipeline already counts `NoText`, which covers rejected blocks. Extending `OcrOutcome` with a statistics payload is unnecessary API churn for this change.

### D6. License and provenance

The SCOWL/ESDB copyright and source notices are copied into the repository's third-party notices, and `data/README.md` points to the exact SCOWL release and generated file. The list is distributed under the SCOWL MIT-like terms; the application remains MIT OR Apache-2.0.

`wordfreq` is intentionally not embedded because its model files are CC BY-SA 4.0.

## Risks / Trade-offs

- **A valid line with no known words is rejected** → use anchors, title-case names, short-token preservation, and block-level evaluation; keep the initial thresholds conservative; add tests with dialogue from more than one game.
- **A garbled line with one common word survives** → accepted. The goal is obvious garbage, not perfect classification; false negatives are less harmful than hiding dialogue.
- **Correctly recognized world text survives** → accepted and documented. `AMBULANCE`, license plates without gibberish, menus, and stream chat need a semantic or geometry filter, which is a separate change.
- **A valid OCR-glued line is rejected** → segmentation and function-word anchors handle `TakeSalvatorehome.` and `GetthetruckawavfromtheCasino!`; add regression tests for both.
- **The threshold is overfitted to GTA** → include the existing P5R/English fixtures and generic valid lines in tests; record the live corpus used for tuning in the change notes.
- **Lexicon size grows the binary** → ~384 KB uncompressed; acceptable for an offline filter. Document it.
- **Japanese garbage is unaffected** → explicit non-goal; a future change can add a tokenizer or n-gram pack.
- **A malformed embedded list blocks OCR** → fail open and warn once; never make OCR availability depend on the filter.

## Migration Plan

No configuration or persistent-state migration. Rebuild the application to embed the new data file. Rollback is a code revert; existing translation caches are unaffected.

## Open Questions

- Should the filter later get an `off`/`balanced` setting if live use shows false positives? Deferred; this change has no user-facing control.
- Should the same approach be extended to Japanese with a tokenizer pack? Deferred; it needs a much larger dictionary and a separate design.
