# Tasks

## 1. Domain model and profile persistence

- [x] 1.1 Add `TranslationStyle` to `crates/overglot-core/src/translation.rs`: variants for all 14 presets, `Default = Neutral`, kebab-case serde, `as_str`, `Display`, `FromStr`, and `ALL`; export it from `crates/overglot-core/src/lib.rs`. Verify with `cargo test -p overglot-core` and unit tests covering every id, the default, and rejection of an unknown id.
- [x] 1.2 Add `translation_style` to `GeneralConfig` with a `Neutral` default, and parse it in `RawGeneral` and `RawProfileGeneral`; an unknown value must emit the existing configuration warning and fall back to `Neutral`. Verify with `cargo test -p overglot-settings --test config --test profiles` plus tests for a missing key, an invalid value, profile round-trip, and new-profile inheritance.
- [x] 1.3 Document the new `[general] translation_style` key, its `neutral` default, and per-profile scope in `README.md` and the config-file section of `docs/settings.md`. Verify the documented TOML matches the field names emitted by a profile round-trip test.

## 2. Prompt construction and cache identity

- [x] 2.1 Change `PromptBuilder::new` in `crates/overglot-translation/src/prompt.rs` to require a `TranslationStyle`, add the built-in instruction catalog for every non-neutral preset, and preserve the exact current system prompt for `Neutral`. Every non-neutral style must append the no-invention constraint after the base rules. Verify with `cargo test -p overglot-translation --test prompt` and new tests for the neutral prompt, a genre instruction, and untrusted instruction-like subtitle text.
- [x] 2.2 Update `crates/overglot-translation/tests/cache.rs` to prove that identical text under different styles produces different cache keys, the same style reproduces the key, and a style change does not clear or rewrite the cache journal. Verify with `cargo test -p overglot-translation --test cache`.
- [x] 2.3 Update remaining `PromptBuilder::new` call sites in translation tests and `crates/overglot-app/tests/translation_e2e.rs` for the new argument, using `Neutral` where the test is not about style. Verify with `cargo test -p overglot-translation` and `cargo test -p overglot-app --test translation_e2e`.

## 3. Pipeline, runtime, and settings UI

- [x] 3.1 Add `translation_style` to `PipelineConfig` in `crates/overglot-app/src/pipeline/state.rs`, use it in both `PromptBuilder` constructions, and copy it from `config.general.translation_style` in `runtime::pipeline_config`. Verify with `cargo test -p overglot-app --test pipeline` and a test showing a style-only settings change alters the next request's cache identity.
- [x] 3.2 Pass the style into the translator prompt in `runtime::load_translation` and treat a style change as a translation change in `runtime::on_settings_changed`, so the client and pipeline reload without restarting. Verify with `cargo test -p overglot-app` including a runtime test that a style-only config update clears/reloads the translation client and `pipeline_config` carries the new value.
- [x] 3.3 Add the **Стиль перевода** card to `SettingsApp::translation_page` in `crates/overglot-app/src/settings_ui/pages.rs`: a combo box over `TranslationStyle::ALL`, Russian labels, a description of the selected preset, and help text stating that tone changes only the style, the value is per profile, and `neutral` is literal. Verify with `cargo test -p overglot-app` and a unit test asserting every style has a non-empty label and description.
- [x] 3.4 Update the Translation page description and the "Languages and context" section in `docs/settings.md` with the style control, preset list, per-profile scope, live application, and unchanged cache behavior. Verify the documented control names and preset labels match the UI strings.

## 4. Integration verification

- [x] 4.1 Run `cargo fmt --all --check`, `cargo check --workspace`, and `cargo test --workspace`; confirm all pass.
- [x] 4.2 Run `openspec validate add-translation-style-presets --strict` and confirm the change has no validation errors or warnings.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived result and that the main specs contain the style requirements.
