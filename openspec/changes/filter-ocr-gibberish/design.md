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

The filter needs a list of credible English words, not precise frequencies. SCOWL/ESDB size 35 yields about 43.9k raw entries, which normalize to roughly 38.9k unique lowercase words (about 345 KB plain text), including inflections and common proper names, under an MIT-like license. It is generated at fetch time and embedded in the binary, so the runtime remains offline.

A prototype over 493 unique lines from the live translation cache rejected all 27 observed garbage/world-text blocks and preserved the valid dialogue. The list contains `ambulance`, `saboteurs`, and `reinforcements`, so inflected dialogue is covered. `Toni` and `Salvatore` are not in the size-35 list (ESDB ranks first names at size 50); the title-case-name allowance in D3 preserves them instead.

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
3. For longer tokens, mark a token known when it is in the lexicon, is a title-case name of two or more characters (a lone OCR letter is not a name), or can be segmented into lexicon words covering at least 80% of its characters. The segmentation DP allows segments of length 3 or more, plus `a` and `i`, and is capped at 64 characters per token; the recorded corpus contains glued dialogue up to 41 characters.
4. Compute `coverage` as known characters divided by characters in tokens of length 4 or more. A known token contributes all of its characters; an unknown token contributes only characters covered by lexicon segments of four or more characters, so short coincidental matches (`coo` inside `LCOOG`) cannot rescue a block. With no long tokens, coverage is 1.0.
5. Compute `has_anchor`: a lexicon word of two or more characters, a title-case name, or a common function word (`the`, `you`, `to`, `is`, `and`, `for`, `not`, `that`, `this`, `a`, `i`, etc.) appears as a standalone token (lone letters anchor only through the function-word list, since the lexicon contains `A`-`Z` as notes and grades), or lexicon segments of four or more characters cover at least half of an OCR-glued token (`take`+`home` inside `TakeSalvatorehome`; a `cent` fragment inside `LFONECENTINFI` does not anchor).
6. Compute `shape_bad`: a long token has a consonant run of 5 or more, no vowel, a vowel run of 3 or more, or 3+ identical consecutive letters.

Initial rejection rules:

```text
no long tokens                                      -> keep
coverage < 0.35 and no anchor                       -> reject
coverage < 0.55 and no anchor and shape_bad         -> reject
every long token is shape_bad and no anchor         -> reject
otherwise                                           -> keep
```

The thresholds are constants in the OCR crate and are covered by tests; they are not user settings. The rules are deliberately AND-heavy: low coverage alone is not enough to reject, and a single anchor protects a line with an otherwise unknown word.

Examples from the live corpus:

| Block | Coverage | Anchor | Verdict |
|---|---:|---|---|
| `IFONFSFNTINFI` | 0.00 | no | reject |
| `AMRUL ANCE` | 0.00 | no | reject |
| `AMRIIIANCE` | 0.00 | no | reject |
| `LC9673 FRFFWAY` | 0.00 | no | reject |
| `Take out the Sindacco saboteurs!` | 1.00 | `the`, `out` | keep |
| `He's makina a run for it!` | ~0.67 | `a`, `for`, `it` | keep |
| `TakeSalvatorehome.` | ~0.47 | `take`, `home` segments | keep |

The coverage figures are the implemented values; the prototype reported
slightly different intermediate numbers (for example 0.23 for
`IFONFSFNTINFI` from a three-character `tin` match) that produced the same
verdicts.

### D4. Generate a pinned list at fetch time and embed it

The normalized list is generated from the upstream ESDB checkout pinned to release `rel-2026.02.25` with:

```sh
./scowl --db scowl.db word-list 35 A 1
```

then split into alphabetic tokens, lowercased, de-duplicated, and sorted. `scripts/fetch-lexicon.sh` clones the upstream repository at that tag into a local cache, builds the SQLite database, runs the command, normalizes the output, verifies the SHA-256 recorded in `crates/overglot-ocr/data/lexicon.toml`, and atomically replaces `data/en-35.txt`. The manifest pins the upstream repository, tag, generation parameters, byte size, SHA-256, and license; there is no self-hosted release asset to publish or mirror. The normalized file is not committed to the repository.

`scripts/fetch-lexicon.sh` skips the fetch when the installed file's hash already matches, so it is idempotent. The generated file is gitignored.

`build.rs` copies the verified list into `OUT_DIR`. If the file is absent, empty, or does not match the manifest, it writes an empty fallback and emits a `cargo:warning`. Release CI runs the fetch script before the build and sets `OVERGLOT_REQUIRE_LEXICON=1`; with that flag, a missing or invalid list fails the build instead of shipping a disabled filter. CI caches the file by SHA.

The lexicon module uses `include_str!(concat!(env!("OUT_DIR"), "/en-35.txt"))` and a `OnceLock` to build a `HashSet<&'static str>` on first use. A 39k-word set is a few megabytes of memory and takes milliseconds to build; this is negligible against OCR inference. A missing or empty embedded list fails open with one warning. `data/README.md` records the exact generation command, release tag, upstream URL, hash, normalization step, and license pointer.

Downloading a pre-built list inside `build.rs` was rejected: it makes `cargo build` non-hermetic, fails offline and distribution-package builds, and repeats network work for every clean target directory. The fetch script is a pre-build/CI step, so normal builds only read a local file. Generating from the pinned upstream tag was chosen over self-hosting a release asset because the project has no published remote yet and the upstream tag already pins the exact source; the recorded SHA-256 keeps the derived list reproducible.

Alternatives:

- **Commit the generated file to the repository**: simplest and fully offline, but adds a ~345 KB generated blob; rejected at the user's request.
- **Self-hosted release asset downloaded by the script**: convenient once published, but requires maintaining and mirroring a derived asset for a repository without a remote; rejected at the user's request in favor of generating from the pinned upstream tag.
- **Separate lexicon crate**: Cargo would handle download and caching, but adds a release cycle and another published package.
- Sorted static array plus binary search: lower memory, but segmentation performs many lookups per frame; the hash set is simpler and fast enough.
- Build-time perfect hash: removes startup cost but adds a build dependency and complexity.

### D5. No new diagnostics API

A rejection logs at debug level with the block, coverage, anchor, and shape flags. The pipeline already counts `NoText`, which covers rejected blocks. Extending `OcrOutcome` with a statistics payload is unnecessary API churn for this change.

### D6. License and provenance

The SCOWL/ESDB copyright and source notices are copied into the repository's third-party notices. `data/README.md` points to the exact SCOWL release, generation command, pinned asset, and SHA-256. The release asset also carries the notice, and the application's license/third-party page includes it. The list is distributed under the SCOWL MIT-like terms; the application remains MIT OR Apache-2.0.

The fact that the list is downloaded at build time does not remove the notice obligation: the data still ships inside the binary and the asset. `wordfreq` is intentionally not used because its model files are CC BY-SA 4.0.

## Risks / Trade-offs

- **A valid line with no known words is rejected** → use anchors, title-case names, short-token preservation, and block-level evaluation; keep the initial thresholds conservative; add tests with dialogue from more than one game.
- **A garbled line with one common word survives** → accepted. The goal is obvious garbage, not perfect classification; false negatives are less harmful than hiding dialogue.
- **Correctly recognized world text survives** → accepted and documented. `AMBULANCE`, license plates without gibberish, menus, and stream chat need a semantic or geometry filter, which is a separate change.
- **A valid OCR-glued line is rejected** → segmentation and function-word anchors handle `TakeSalvatorehome.` and `GetthetruckawavfromtheCasino!`; add regression tests for both.
- **The threshold is overfitted to GTA** → include the existing P5R/English fixtures and generic valid lines in tests; record the live corpus used for tuning in the change notes.
- **Lexicon size grows the binary** → ~384 KB uncompressed; acceptable for an offline filter. Document it.
- **A clean checkout has no generated list** → local builds fail open with a warning and the filter disabled; release CI requires the fetched list. Document `scripts/fetch-lexicon.sh` prominently.
- **The pinned upstream tag becomes unavailable** → pin the tag and the derived SHA-256, cache the generated file by hash in CI, and allow a vendored `data/en-35.txt`; release builds fail rather than silently shipping without the filter.
- **Offline or distribution-package builds cannot fetch** → allow `data/en-35.txt` to be supplied from a vendored path; builds without it remain fail-open, while release builds set `OVERGLOT_REQUIRE_LEXICON=1`.
- **The generated file drifts from the manifest** → the fetch script and `build.rs` both verify size and SHA-256; the manifest records the SCOWL version and generation command.
- **Japanese garbage is unaffected** → explicit non-goal; a future change can add a tokenizer or n-gram pack.
- **A malformed embedded list blocks OCR** → fail open and warn once; never make OCR availability depend on the filter.

## Migration Plan

No configuration or persistent-state migration. Run `scripts/fetch-lexicon.sh` (or the release CI fetch step) before building to embed the list. A build without the list still starts but disables the English lexical filter; release CI sets `OVERGLOT_REQUIRE_LEXICON=1` so a missing list fails the build. Rollback is a code revert; existing translation caches are unaffected.

## Open Questions

- Should the filter later get an `off`/`balanced` setting if live use shows false positives? Deferred; this change has no user-facing control.
- Should the same approach be extended to Japanese with a tokenizer pack? Deferred; it needs a much larger dictionary and a separate design.
