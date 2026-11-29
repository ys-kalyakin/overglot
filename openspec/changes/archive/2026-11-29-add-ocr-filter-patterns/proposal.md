# Proposal

## Why

The built-in OCR filters deliberately preserve plausible-looking text, so game-specific debris that looks like real words still reaches translation. Live sessions show vehicle license plates and HUD fragments passing both the character checks and the English lexical filter because they cannot be distinguished from valid text without game knowledge. Users need a manual escape hatch for the garbage their game produces.

## What Changes

- Add an ordered list of user-defined regular expressions (`pipeline.filter_patterns`) to each game profile, stored in the profile TOML file. The global configuration keeps an empty default used when creating a new profile.
- Apply the patterns to every recognized text block in the pipeline before the minimum-length check, the built-in dialogue heuristics, line creation, and translation. Every match is removed from the text; the remaining text continues through the normal pipeline. When nothing remains, the recognition is treated as no text: no line, no translation request, and no overlay slot.
- Allow multiple patterns to match the same block. Patterns are evaluated independently against the original recognized text and the union of their matches is removed, so the order of the list does not change the result.
- Add diagnostics for filter matches and for recognitions emptied by the filter, plus a distinct skip reason.
- Add a multiline editor to the Advanced settings page: one expression per line, a short explanation, an example for license plates, and inline validation. Valid edits apply to the running pipeline without restarting it.
- Use Rust `regex` syntax with Unicode support. Matching is case-sensitive by default; `(?i)` enables case-insensitive matching. Validate pattern count (up to 64) and length (up to 512 characters).
- On load, drop invalid expressions with a warning and keep the remaining expressions usable. The settings window refuses to save an invalid list and shows the compile error next to the editor.
- Keep the existing OCR confidence, character, duplicate, minimum-length, and English lexical filters unchanged. Custom patterns are additive and run after OCR has produced text.
- Document the setting, the syntax, limits, and examples, and add coverage for profile persistence, runtime application, fragment removal, empty-after-filter behavior, invalid patterns, and diagnostics.

Out of scope: automatic learning of garbage patterns, per-line filtering inside the OCR crate before assembly, PCRE features such as lookaround and backreferences, replacing the built-in heuristics, translation-prompt changes, and matching translated output.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `auto-translation-pipeline`: adds custom regex filtering before line creation and translation, defines fragment-removal and empty-result behavior, and extends filtering diagnostics.
- `app-settings`: adds the per-profile pattern editor, persistence, validation, and live application to the running pipeline.
- `game-profiles`: adds the filter pattern list to the fixed set of per-game profile overrides.

## Impact

- `crates/overglot-settings`: new profile and configuration field, TOML parsing and serialization, validation, controller round-tripping, and tests.
- `crates/overglot-app`: pipeline filter application, diagnostics, runtime wiring, Advanced settings editor, and tests.
- `Cargo.toml` and crate manifests: direct `regex` dependency for settings validation and pipeline matching.
- Documentation: `docs/usage.md`, `docs/pipeline.md`, and the settings help text. No configuration version bump: the new field is optional and defaults to an empty list.
