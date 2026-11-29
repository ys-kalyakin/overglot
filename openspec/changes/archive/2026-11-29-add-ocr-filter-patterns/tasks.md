# Tasks

## 1. Shared filter module and dependency

- [x] 1.1 Add `regex` as a workspace dependency and to `overglot-settings` and `overglot-app`; verify `cargo check --workspace` resolves the dependency
- [x] 1.2 Add `overglot-settings/src/filters.rs` with the 64-pattern and 512-character limits, bounded `RegexBuilder` compilation, TOML sanitization, and save-time validation; verify unit tests cover valid, invalid, oversized, over-count, blank, and whitespace-padded input
- [x] 1.3 Export the filter helpers and constants from `overglot-settings`; verify `cargo test -p overglot-settings filters` passes

## 2. Configuration and profile persistence

- [x] 2.1 Add `filter_patterns` to the settings `PipelineConfig` and `RawPipeline`, including default, parse sanitization with warnings, TOML serialization, and `Config::validate`; verify config round-trip and invalid-expression tests pass
- [x] 2.2 Add `filter_patterns` to `Profile`, `RawProfile`, and the profile TOML document with an optional skipped-empty `[pipeline]` section; verify missing-field default, round-trip, and invalid-expression-drop tests pass
- [x] 2.3 Update `Profile::from_config`, `Profile::apply_to`, and `SettingsController::try_update` so the active profile owns the effective list while the global file keeps the new-profile default; verify controller tests show edits and duplicates stay in profiles
- [x] 2.4 Run `cargo test -p overglot-settings` and confirm existing config and profile tests still pass

## 3. Pipeline filtering and diagnostics

- [x] 3.1 Add `filter_patterns` to the app `PipelineConfig` and populate it from the effective settings in `runtime::pipeline_config`; verify a runtime config test observes the active profile's list
- [x] 3.2 Compile the patterns in `Pipeline::with_cache` and rebuild them in `settings_changed`, skipping invalid expressions with a warning; verify tests cover live list changes and an invalid expression leaving OCR and valid patterns usable
- [x] 3.3 Implement fragment removal as the union of independent matches with whitespace normalization and zero-length matches ignored; verify tests cover a plate inside dialogue, multiple patterns in either order, no match, Japanese text, and a word-boundary example
- [x] 3.4 Apply the filters in `handle_text` before the minimum-length check and treat an empty result as no text; verify tests cover empty-after-filter producing no line, translation, or slot, provisional-line discard, and history linger
- [x] 3.5 Add `filter_fragments_removed` and `filtered_text_ignored` diagnostics plus the `filtered` skip reason; verify tests observe both counters and the skip reason
- [x] 3.6 Run `cargo test -p overglot-app pipeline` and confirm the existing pipeline tests still pass

## 4. Settings editor

- [x] 4.1 Add a buffered multiline editor to the Advanced page with one expression per line, the active-profile label, syntax help, and the plate example; verify the buffer-to-list helper trims lines and ignores blanks
- [x] 4.2 Re-sync the editor buffer when the draft is recreated, the active profile changes externally, or the draft is reverted; verify settings-UI tests cover profile refresh without losing a valid edit
- [x] 4.3 Route compile and limit errors through `pipeline.filter_patterns` inline validation, keeping the persisted list unchanged while invalid text remains in the editor; verify a draft with an invalid expression fails to save and reports the field
- [x] 4.4 Run `cargo test -p overglot-app settings_ui` and confirm the settings page tests still pass

## 5. Documentation

- [x] 5.1 Document the per-profile `pipeline.filter_patterns` setting, syntax, case sensitivity, limits, plate example, and broad-pattern warning in `docs/usage.md` and `docs/pipeline.md`; verify the documented example compiles and matches the documented sample in a test
- [x] 5.2 Document the `filtered` skip reason and the debug log for removed fragments; verify the instructions name the exact diagnostic fields and `RUST_LOG` command

## 6. Integration verification

- [x] 6.1 Run `cargo fmt --check`, `cargo check --workspace`, and `cargo test --workspace`; fix any failures
- [x] 6.2 Run `openspec validate add-ocr-filter-patterns --strict` and confirm all delta specs pass
