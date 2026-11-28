# Proposal

## Why

Live GTA: Liberty City Stories sessions show OCR false positives reaching translation and the overlay. The captured bottom strip contains pavement texture, license plates, and vehicle liveries; PP-OCRv6 returns plausible-looking Latin strings such as `IFONFSFNTINFI`, `AMRUL ANCE`, `AMRIIIANCE`, `LC9028 IFONFSFNTINFI`, and `LCOOG TAYI`. They pass the current character-level plausibility filter, get translated, and pollute the panel.

The existing filter checks character classes, symbols, and degenerate repetition only. It cannot distinguish a real English word from a word-shaped texture hallucination. The recent translation cache shows repeated bursts of such strings with transliterated "translations", while valid dialogue in the same sessions must be preserved.

## What Changes

- Add a pinned SCOWL/ESDB size-35 English word list (MIT-like license) at build time: a fetch script generates the normalized list from the pinned upstream ESDB tag and verifies its SHA-256, and `build.rs` embeds it into `overglot-ocr`. The generated list is not committed; there is no runtime download for English.
- Add a release/CI pre-build step that fetches the pinned list and requires it for release builds; local builds without the list remain buildable but run with the lexical filter disabled and a warning.
- Add a conservative word-level plausibility gate for English after reading-order assembly and normalization, before returning `OcrOutcome::Text`.
- Reject only blocks with multiple independent garbage signals: low dictionary coverage, no lexical anchors, and/or implausible word shape. Preserve proper names, short interjections, numbers, OCR-glued words, and blocks with recognizable function words.
- Keep the existing character, script, confidence, minimum-length, and duplicate checks unchanged.
- Log rejected blocks and reasons at debug level; no new user-facing setting or configuration key.
- Add the SCOWL copyright and source notices to the project's third-party notices, document the list provenance and regeneration command, and include the notice with the distributed list asset.
- Add unit and integration tests using the observed garbage strings and valid dialogue from the live sessions.

Out of scope: runtime dictionary downloads, Japanese lexical filtering, LLM-based semantic filtering, region/geometry heuristics, and changes to translation prompts or overlay rendering.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `subtitle-ocr`: adds English lexical plausibility filtering before recognized text is returned, defines preservation and fail-open behavior, and requires rejected blocks to produce no text and no translation request.

## Impact

- `crates/overglot-ocr`: new lexicon module, `build.rs` embedding from a generated file, `text.rs` assembly filtering, OCR tests.
- Build and CI: new pinned lexicon manifest, `scripts/fetch-lexicon.sh`, release/CI pre-build fetch step, and a gitignored generated word list.
- `crates/overglot-app`: pipeline tests only; garbage must arrive as `OcrOutcome::NoText` and must not create translation requests or panel entries.
- Licensing and documentation: new third-party notice for SCOWL/ESDB, `data/README.md` provenance, `docs/ocr.md`, `docs/usage.md`, and `README.md` license references.
- No configuration schema, capture, translation-provider, or overlay changes. No runtime network access.
