# Design

## Context

See `proposal.md` for motivation and the delta specs for required behavior.

The OCR path ends in `crates/overglot-ocr/src/text.rs::assemble`, which joins all
recognized lines into one normalized block and returns `OcrOutcome::Text`. By the
time `crates/overglot-app/src/pipeline/state.rs::handle_text` sees the block, the
individual OCR lines and boxes are gone. `handle_text` is the single entry point
before the minimum-length check, `looks_like_dialogue`, duplicate handling, line
creation, and translation.

Game-specific values live in the active profile. `Profile::apply_to` overlays them
onto the merged `Config`; `SettingsController::try_update` writes profile-owned
fields to the active profile and global fields to the global TOML file. OCR
engine settings are global, and changing them rebuilds the OCR service and its
models. Filtering in the pipeline therefore avoids OCR model reloads while the
user edits patterns.

`overglot-settings` already parses user-edited TOML with per-field sanitization
and warnings. `Config::validate` and `Profile::validate` reject invalid values
before writing, and `SettingsDraft` exposes the latest validation error to the
settings UI for inline display.

## Goals / Non-Goals

**Goals:**

- Remove user-specified garbage fragments from recognized text before any
  translation or overlay work, while preserving the remaining dialogue.
- Keep the setting per game profile and editable in the running application.
- Keep existing profiles and global configuration files loadable without a
  version bump.
- Reject invalid regular expressions at configuration boundaries and fail open
  in the pipeline if one slips through.
- Make matches and emptied recognitions observable in diagnostics.

**Non-Goals:**

- Filter individual OCR lines before assembly; the line structure is no longer
  available at the pipeline entry point, and the chosen behavior removes
  fragments from the assembled block.
- Replace or weaken the built-in OCR plausibility, lexical, length, or duplicate
  filters.
- Match translated text or modify translation prompts.
- Support PCRE features that Rust `regex` does not implement, such as
  lookaround and backreferences.
- Add an interactive pattern tester or automatic pattern learning.

## Decisions

### D1. Store raw expressions as `pipeline.filter_patterns` in the profile and global config

Add `filter_patterns: Vec<String>` to `PipelineConfig` and to `Profile`. The
profile TOML gets an optional `[pipeline]` section with a `filter_patterns`
array; the global `[pipeline]` section gets the same key as the default used
when creating a profile. `Profile::from_config` copies the global value and
`Profile::apply_to` replaces the merged value, matching how region, languages,
and dialogue modes already work.

Keeping strings in `Config` rather than compiled regex objects lets the
settings draft hold a syntactically invalid list until the user fixes it:
`Config::validate` fails, auto-save leaves the persisted file unchanged, and the
inline error appears next to the editor. Compiling at load time instead would
force the draft to hide invalid input or save the previous list silently.

The global section is only a default for new profiles. The effective list is the
active profile's list, and the settings editor labels it accordingly.

Alternatives:

- **Profile-only field without a global key**: avoids a confusing global
  default, but breaks the existing rule that the global document stores defaults
  for profile-owned settings and complicates config round-tripping.
- **Compiled patterns in the config model**: saves a recompile on load, but
  makes an invalid draft impossible to represent and weakens inline validation.

### D2. Apply filters in the pipeline after OCR assembly

`handle_text` receives the final normalized block and already owns all
pre-translation decisions. Applying the filters there means:

- fragments can be removed while the remaining text still goes through the
  minimum-length, dialogue, duplicate, and idle checks;
- the OCR crate and model service stay untouched, so editing a pattern does not
  rebuild or reload OCR models;
- profile switches and live settings changes already reach the pipeline through
  `PipelineEvent::SettingsChanged`.

Filtering inside the OCR crate would require passing the profile's list into
`TextOptions` or the OCR engine, rebuilding the engine after edits, and defining
line-level semantics even though the user asked for fragment removal.

### D3. Remove the union of independent matches, then normalize whitespace

For each recognition:

1. Trim the OCR text.
2. For every compiled pattern, collect non-overlapping match ranges from the
   original text. Ignore empty ranges.
3. Merge overlapping or adjacent ranges.
4. Copy the unmatched slices into a new string.
5. Trim it and collapse whitespace.

Evaluating every pattern against the original text and removing the union makes
the result independent of list order. Sequential `replace_all` calls would let a
later pattern match text exposed by an earlier removal, which is harder to
explain and to reproduce.

Removal inserts no separator. A pattern that cuts a word in half therefore
leaves the surrounding characters adjacent; normalization only collapses the
whitespace that remains. This is why the help text recommends word boundaries
and a plate example instead of a bare digit pattern.

Zero-length matches (`^`, `a*`, and similar) are ignored so a pattern cannot
"match" without removing anything or inflate the match counter.

### D4. Filter before the minimum-length check, and treat an empty result as no text

The order inside `handle_text` becomes:

1. Trim.
2. Apply custom filters.
3. If the result is empty, increment the filtered-text counter, set the skip
   reason to `filtered`, and call `handle_no_text`.
4. Otherwise continue with `min_text_chars`, `looks_like_dialogue`, idle
   observation, duplicate handling, growth, and line creation as today.

Filtering first means a garbage block cannot pass the minimum-length check
because its length came from the junk, and the remaining dialogue is judged by
the existing heuristics. Calling `handle_no_text` for an emptied recognition
reuses the established behavior: a provisional line is discarded, history
linger starts as absence, and no translation or overlay slot is allocated.

A recognition with matches that still leaves text continues normally and is not
counted as skipped. It does increase the fragment-match diagnostic.

### D5. Share compilation limits through a small settings filter module

Add a `filters` module to `overglot-settings` exporting:

- `MAX_PATTERNS = 64` and `MAX_PATTERN_CHARS = 512`;
- `compile(pattern)` using `regex::RegexBuilder` with a bounded compiled size,
  so a pathological expression cannot consume unbounded memory;
- `sanitize(input, field, warnings)` for TOML loading: trim, drop empty
  entries, enforce limits, compile, and report each dropped entry;
- `validate(patterns, field)` for save-time validation with the same rules.

The app compiles the active list with `compile` in `Pipeline::with_cache` and
`settings_changed`, storing the valid `Regex` values alongside the configuration
strings. The settings crate and the pipeline therefore agree on syntax and
limits. If a programmatic configuration bypasses validation, the pipeline logs
and skips the invalid pattern without disabling recognition.

Rust `regex` has linear-time matching and Unicode character classes enabled by
default. Matching remains case-sensitive unless the user writes `(?i)`, which
keeps the expression semantics predictable and gives users an explicit escape
hatch for OCR case variation.

### D6. Put a buffered multiline editor on the Advanced page

The Advanced page already owns `pipeline.*` controls such as the minimum text
length, and `page_for_field("pipeline.filter_patterns")` resolves there. Add a
"Фильтры OCR" card near the minimum-length control with a multiline text field
containing one expression per line.

The text field needs its own `String` buffer in `SettingsApp`: a `Vec<String>`
cannot represent an in-progress blank line or preserve the caret while a line is
incomplete, and the invalid text must remain visible after a failed auto-save.
On every edit the buffer is split into lines, each line is trimmed, blank lines
are dropped, and the result is written to `config.pipeline.filter_patterns`. The
buffer is re-synced from the effective configuration when the settings draft is
recreated, the active profile changes externally, or the draft is reverted.

Help text states that expressions use Rust regex syntax, are case-sensitive
unless `(?i)` is used, that matching fragments are removed, and that a broad
pattern can remove real dialogue. The plate example `(?i)\b[A-Z]{2}\s?\d{4}\b`
matches `LC 5241`. Compile errors use the existing inline-error path with the
`pipeline.filter_patterns` field name.

### D7. Extend filtering diagnostics

Add `filter_fragments_removed` and `filtered_text_ignored` to `Diagnostics`.
`filter_fragments_removed` counts removed fragments across patterns;
`filtered_text_ignored` counts recognitions emptied by the filters. An emptied
recognition sets `last_skip_reason` to `filtered`. Each removed fragment is
logged at debug level with its pattern and text so a user can tune expressions
with `RUST_LOG=debug`; normal text is not logged at higher levels.

## Risks / Trade-offs

- **An overbroad pattern deletes valid dialogue** → the editor help warns about
  broad patterns, recommends word boundaries, and debug logs show exactly what
  was removed. A wrong pattern stays confined to one profile.
- **Removal concatenates neighboring words** → whitespace is collapsed, but
  patterns that cut inside a word can still join fragments; the help text
  recommends matching whole garbage tokens and their separators.
- **A user expects the whole line to disappear** → the setting is documented as
  fragment removal; an empty remainder still suppresses the whole recognition.
- **Invalid expressions in hand-edited files** → loading drops them with a
  warning and keeps the rest; the settings window refuses to save them, and the
  pipeline skips any that bypass validation.
- **A pathological expression consumes compile memory or match time** → Rust
  regex matching is linear, and compilation uses a bounded size limit plus the
  64-pattern/512-character limits.
- **Every OCR pass runs up to 64 expressions** → the text block is short and
  `regex` matching is linear; the cost is negligible compared with OCR and
  translation. Users can anchor patterns to keep them cheap.
- **The UI buffer and profile switching drift** → buffer re-synchronization is
  extracted into a helper and covered by tests at the settings-UI boundary.
- **Global defaults confuse per-profile behavior** → the editor is labeled as
  part of the active profile, and documentation states that the global value is
  only the starting point for a new profile.

## Migration Plan

- No configuration or profile version bump. Missing `pipeline.filter_patterns`
  or a missing profile `[pipeline]` section loads as an empty list. Empty
  profile filter lists are omitted when serializing so existing profile files
  stay tidy.
- A global configuration save adds `filter_patterns = []` to `[pipeline]`;
  older versions ignore the unknown key, so rollback is a code revert with no
  data migration.
- Invalid expressions already present in a file are dropped from the effective
  configuration with a startup warning; the next settings-window save rewrites
  the sanitized list.
- Update `docs/usage.md` and `docs/pipeline.md` with the setting, syntax,
  limits, examples, and debug-log instructions.

## Open Questions

- Whether to add a live "test against this text" control to the editor after
  real-world use. The current design relies on debug logs, and adding a tester
  later would not change the configuration schema or pipeline behavior.
