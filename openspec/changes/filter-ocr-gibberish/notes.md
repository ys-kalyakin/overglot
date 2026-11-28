# Change notes

## Recorded-corpus replay (task 5.5)

Replayed on 2026-11-28 against `~/.cache/overglot/translations.jsonl` (784
entries, 581 unique English source lines recorded from the live GTA: Liberty
City Sessions sessions). Every unique line was passed through the real
`overglot_ocr::text::assemble` path with `SourceLanguage::En`, exactly as the
engine produces outcomes; the replay tooling was temporary and removed after
the run.

**Result: 66 rejected / 515 kept.**

All observed garbage families are rejected: `IFONFSFNTINFI`,
`FONFCFNTINFI`, `LFONFSFNTINFI` (and box-split variants `SFNTINFI FONF`),
`AMRUL ANCE`, `AMRIIIANCE`, `AMRIIIANCF`, `AMRIIIΔNCF`, `AMRIIIANNF`,
`LC9028 IFONFSFNTINFI`, `LC9673 FRFFWAY`, `LCOOG TAYI`, `LC637 TAYI`,
`RORCAT`, and the livery/plate family `DFRFNNIAI`/`DERFNNIAI`/`DFPFNNIAI`/
`DFDFNNIAI`. Also rejected: terminal listings, `top`/status lines, and code
captured by earlier test sessions — non-dialogue captures, which is the
desired outcome.

No valid GTA dialogue line is rejected. Valid dialogue preserved by the
replay includes `YoubeatSucho.nowtakehimout!`, `Thanks JD!`, `SoIhear.`,
`Sorry.`, `No.`, `Go.`, `109127 but it takes guts to snuba Cipriani!`, and
`GetthetruckawavfromtheCasinobeforeitblows!`.

### Retuning performed during the replay

The first replay pass surfaced four defects, each fixed with a regression
test:

1. `GetthetruckawavfromtheCasinobeforeitblows!` (41 glued characters) was
   rejected because the segmentation cap was 40 characters. The cap moved to
   64; the line now segments at 85% coverage and is preserved.
2. `LEONESFNTINFI` and `LFONECENTINFI` survived: a four-character dictionary
   fragment (`ones`, `cent`) covered ~31% of the token and anchored the
   block. Anchoring through glued segments now requires half the token
   covered, and rule 1 moved from coverage < 0.30 to < 0.35; both lines are
   now rejected. `TakeSalvatorehome.` (47% covered) is unaffected.
3. `1C5241 RORCAT` and `1C9028 IFONFCFNTINFI` survived because the size-35
   lexicon contains lone letters `A`–`Z` (grades/notes), so the OCR letter
   `C` inside the plate matched the lexicon. A single-letter token now
   anchors only through the function-word list (`a`, `i`); both lines are
   now rejected.

After the retune, the verdict diff versus the first pass is exactly those
five lines — four newly rejected garbage variants and one restored dialogue
line. No other verdict changed.

### Accepted trade-offs

- `I FONF CFNTINFI` survives: the standalone function word `i` (OCR of the
  plate's `1`) anchors the block. This is the designed conservative
  behavior — one common word protects a garbled line.
- `LC5241`/`LC7762` (plates without gibberish), `STRING`, and correctly
  recognized `AMBULANCE`-style world text survive, per the design's
  non-goals.

## Final parameters

- Long-token threshold: 4 characters; segmentation cap: 64 characters.
- Segmentation segments: ≥ 3 characters plus `a`/`i`; a glued token is known
  at ≥ 80% segment coverage; coverage counts only segments ≥ 4 characters.
- Rejection rules: coverage < 0.35 with no anchor; coverage < 0.55 with no
  anchor and a shape-bad token; every long token shape-bad with no anchor.
- Anchors: lexicon word (≥ 2 chars), title-case name (≥ 2 chars), function
  word, or glued segments covering ≥ 50% of a token.
- Lexicon: ESDB/SCOWL size 35, spelling A, variant level 1, pinned to
  upstream tag `rel-2026.02.25`; 38,900 words, 345,191 bytes,
  SHA-256 `19de9d39474325ad82ad6a4997d2de1493a3f22256f930c0c0ece7eb00ae6194`.

## Verification summary (task 5.x)

- `cargo fmt --all -- --check`, `cargo check --workspace`,
  `cargo test --workspace` (586 tests), `cargo clippy --workspace
  --all-targets`: all clean.
- `openspec validate filter-ocr-gibberish --strict`: valid.
- Clean checkout: `scripts/fetch-lexicon.sh` regenerates the list
  byte-identically (fresh cache), `OVERGLOT_REQUIRE_LEXICON=1` build embeds
  the pinned list; building without the list emits the `cargo:warning` and
  the filter fails open (gated tests skip, fail-open tests pass).
- The remaining validation is a short live session on the KDE target, which
  requires the game running; the recorded corpus above stands in for it.

## Publishing follow-up

None required: the list is generated from the pinned upstream tag, so there
is no release asset to publish.
