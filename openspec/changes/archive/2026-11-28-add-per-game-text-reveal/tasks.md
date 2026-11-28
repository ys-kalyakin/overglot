# Tasks

## 1. Domain Type and Effective Timing

- [x] 1.1 Add `TextRevealMode` with `typewriter` and `instant` variants to `overglot-core`, defaulting to `typewriter`, serializing as lowercase, and export it from the crate; verify with a serde roundtrip test.
- [x] 1.2 Add effective-wait helpers to `TextRevealMode` that return zero for `instant` and the configured values for `typewriter`; verify unit tests cover both modes, including zero configured values.

## 2. Global Config and Profile Persistence

- [x] 2.1 Add `dialogue.text_reveal` to the global `DialogueConfig` with a `typewriter` default and parse/validate/serialize it like `advance_mode`; verify missing, valid, and invalid values in the settings config tests.
- [x] 2.2 Add `text_reveal` to the profile model and the `[dialogue]` section of profile TOML; make new profiles copy the global default and `Profile::apply_to` write the active mode; verify profile roundtrip and a missing field defaulting to `typewriter`.
- [x] 2.3 Update `SettingsController::try_update` so the mode is saved in the active profile while the global default stays unchanged; verify both files after an update.
- [x] 2.4 Verify profile duplication copies the mode, renaming preserves it, and a newly created profile uses the global default; add or extend profile and controller tests.
- [x] 2.5 Update the configuration example in `README.md` with the new profile `[dialogue] text_reveal` setting; verify the documented example parses with the settings tests.

## 3. Runtime Pipeline Wiring

- [x] 3.1 Map the active profile's mode to effective `settle_ms` and `growth_settle_ms` when the runtime builds `PipelineConfig`; verify a runtime or settings unit test covers `typewriter` and `instant`.
- [x] 3.2 Verify switching between an instant and a typewriter profile applies the new effective waits through the existing settings-reload path; add or extend a runtime profile-switch test.
- [x] 3.3 Update `docs/pipeline.md` and `docs/performance.md` to describe the per-profile mode, the effective waits, and the zero-wait behavior; verify the described timing matches the implemented mapping.

## 4. Settings UI

- [x] 4.1 Add a segmented `Сразу` / `Печатается` control to the Overlay page's behavior card and bind it to `dialogue.text_reveal`; verify the control changes the active profile's value and the help text names the tradeoff.
- [x] 4.2 Update the advanced pipeline help so the settle and growth sliders are scoped to typewriter profiles, show a note when the active profile is instant, and remove the old global `Текст появляется сразу` button; verify no UI or documentation references to the removed button remain and the page is still reachable.
- [x] 4.3 Add the new field to the settings-page mapping used by tests and verify `dialogue.text_reveal` resolves to the Overlay page.
- [x] 4.4 Update `docs/settings.md` to describe the per-profile control, the global tuning scope, and the removed shortcut; verify the documentation matches the UI labels.

## 5. Integration Verification

- [x] 5.1 Run `cargo fmt --check` and the affected test suites for core, settings, app, and pipeline; verify all pass.
- [x] 5.2 Run `openspec validate add-per-game-text-reveal --strict`; verify the change is valid.
- [x] 5.3 Smoke-test an instant profile: confirm a complete line is translated on the next tick and a growing line receives no growth wait; switch to a typewriter profile and confirm the global waits apply.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived specs contain the new profile behavior and no stale global-only descriptions.
