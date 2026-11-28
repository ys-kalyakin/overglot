# Design

## Context

See `proposal.md` for the motivation. The current pipeline already exposes `settle_ms` and `growth_settle_ms` in the global `PipelineConfig` and waits on them in `pipeline/state.rs`; the settings UI already has global sliders and an instant-text shortcut. Game profiles currently own region, languages, game notes, translation style, and advance mode, while pipeline timing is explicitly global.

The change adds one game-level decision — how the game reveals subtitle text — without moving the raw timing values into every profile.

## Goals / Non-Goals

**Goals:**

- Let each game profile choose `typewriter` or `instant` text reveal.
- Make `instant` remove both the new-line settle wait and the growth wait for that profile.
- Preserve the existing behavior for every profile and configuration file that predates the field.
- Keep the global timing values as the single tuning point for typewriter profiles.
- Apply a profile switch without a restart through the existing settings-reload path.

**Non-Goals:**

- Per-profile numeric timing overrides.
- Automatic detection of typewriter versus instant text.
- Changes to capture cadence, OCR, translation streaming, history linger, or minimum visible time.
- A new settings page or a redesign of the advanced pipeline controls.

## Decisions

### Store a mode, not numbers, in the profile

Add `TextRevealMode { Typewriter, Instant }` next to `AdvanceMode` in `overglot-core`, serialized as lowercase strings. The global `DialogueConfig` gets a `text_reveal` field with a `typewriter` default, and each profile stores its own `[dialogue] text_reveal`.

The profile continues to own game behavior; the global value is only the default for newly created profiles, matching how `advance_mode` already works. Raw `pipeline.settle_ms` and `pipeline.growth_settle_ms` stay in the global configuration.

Alternative considered: put `settle_ms` and `growth_settle_ms` directly in the profile. That gives finer control but duplicates the settings, complicates migration, and does not match the observed need, which is a behavior choice rather than a numeric one.

### Derive effective waits at pipeline-configuration time

Keep the stored global values untouched. When the runtime builds `PipelineConfig`, map the active mode:

```text
typewriter -> (global settle_ms, global growth_settle_ms)
instant    -> (0, 0)
```

The mapping belongs with the mode, for example as small methods on `TextRevealMode`, so it is unit-testable and the pipeline keeps receiving plain numbers. Do not rewrite `config.pipeline` inside profile application: that would make the advanced sliders display profile-specific zeros and would lose the distinction between stored tuning and effective behavior.

Alternative considered: zero the values in `Profile::apply_to`. Rejected because the settings UI and the global file would no longer show the typewriter tuning, and switching back to a typewriter profile would depend on restoring a snapshot.

### Keep the profile format backward compatible

Add the field with a serde default of `typewriter`. Existing profile files parse unchanged and keep using the global waits, which is exactly today's behavior. The global configuration also defaults a missing field to `typewriter`. No profile version bump or rewrite is needed.

### Make the mode explicit and UI-visible

Expose a segmented control in the Overlay page's **Поведение** card, next to the existing `Авто` / `Вручную` advance mode:

```text
Появление текста:  [ Сразу ] [ Печатается ]
```

Help text explains that the choice is saved in the active profile, that `instant` skips stabilization, and that `typewriter` uses the global delays. The advanced settle and growth sliders stay global; their help text names them as tuning for typewriter profiles. Remove the old global "Текст появляется сразу" button, because it changes global values while looking like an active-game setting. If the active profile is `instant`, the advanced section may show a short note that the profile's waits are disabled, but the global sliders stay editable for other profiles.

Alternative considered: put the mode in the advanced pipeline section. Rejected because it is a game behavior, and the existing advance-mode control already establishes the behavior card as the place for per-profile pacing decisions.

### Persist through the existing profile path

`SettingsController::update` already writes profile-owned fields to the active profile and resets those fields in the global candidate. Add `dialogue.text_reveal` to both lists. `Profile::from_config` copies the global default for new profiles, `apply_to` writes the active mode into the merged config, and duplication/rename keep the value through the existing lifecycle operations.

Profile switching already resets the pipeline and sends `SettingsChanged`; the next `PipelineConfig` will pick up the new effective waits without extra runtime plumbing.

## Risks / Trade-offs

- **Instant mode can translate a partial line.** If OCR first sees a fragment of an instant line and the line then grows, the first request is cancelled and the completed line is translated again. Mitigation: the UI help names this tradeoff, duplicate/growth suppression still applies, and the user can switch the profile back to `typewriter`.
- **Global sliders can look ineffective for instant profiles.** Mitigation: label the sliders as typewriter tuning and show a scope note when the active profile is instant.
- **The mode is easy to confuse with advance mode.** Both live in the behavior card. Mitigation: label them by their distinct effects — how the game reveals text versus how the panel advances — and keep the help text short.
- **Existing profiles with customized global zero delays.** They load as `typewriter` and continue to use the global zeros, so their effective behavior is unchanged.
- **Future profiles may need fast typewriter timing.** The mode model does not cover custom per-game waits. This is a deliberate non-goal; a later change can add a `custom` mode without invalidating stored `typewriter`/`instant` values.

## Migration Plan

- Add the field with a `typewriter` default in both the global and profile parsers.
- Existing profile and global files remain valid; no rewrite or version bump is required.
- Verify a profile without the field still waits with the global values, then verify an `instant` profile confirms on the next tick.
- Rollback is safe: an older binary ignores the unknown field, and removing the field returns every profile to the current global-timing behavior.
