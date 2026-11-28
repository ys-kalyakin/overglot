# Proposal

## Why

Games that reveal a complete subtitle line at once currently pay the global settle wait (500 ms) and, when a line grows, the growth wait (1000 ms) before translation starts. Those waits are needed for typewriter-style reveals and for guarding against partial OCR, but the right behavior varies per game. The only control today is global, so shortening the waits for one game changes every other game.

## What Changes

- Add a per-profile `text_reveal` mode with `typewriter` (default) and `instant` values.
- In `instant` mode the effective pipeline settle and growth waits are zero for that profile. In `typewriter` mode the profile uses the global `pipeline.settle_ms` and `pipeline.growth_settle_ms`.
- Keep the two timing values global as tuning for typewriter profiles; the profile selects the behavior, not the raw numbers.
- Expose the mode in the settings UI's game behavior section, with help text that explains the tradeoff and that the choice is saved in the active profile.
- Remove the global "instant text" shortcut from the advanced pipeline controls, since it changes global values while appearing to configure the active game.
- Preserve compatibility: profiles without the new field load as `typewriter` and behave exactly as today. New and duplicated profiles get the mode through the normal profile lifecycle, and switching profiles applies the new effective timing without a restart.

## Capabilities

### New Capabilities

None. The change extends existing game-profile, settings, and pipeline behavior.

### Modified Capabilities

- `game-profiles`: adds the subtitle text reveal mode to the set of per-game overrides and defines its lifecycle, default, and profile-switch behavior.
- `app-settings`: exposes the per-profile text reveal control, clarifies that the timing sliders tune typewriter profiles, and replaces the global instant-text preset.
- `auto-translation-pipeline`: defines how the effective settle and growth waits are derived from the active profile's text reveal mode.

## Impact

- `overglot-core`: new `TextRevealMode` type and the mapping from mode plus configured waits to effective waits.
- `overglot-settings`: global dialogue default, profile TOML parsing and serialization, validation, merge, and controller persistence for the new profile-owned field.
- `overglot-app`: pipeline configuration, settings UI behavior card, removal of the old global instant-text button, and profile-switch coverage.
- Documentation: settings, pipeline, and performance notes that currently describe the global-only waits.
- No capture, OCR, provider, credential, or overlay-surface changes. Existing configuration files remain valid.
