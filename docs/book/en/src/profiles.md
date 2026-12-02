# Profiles

A profile is a named set of per-game choices. Use one profile per game when the
subtitle region, language pair, dialogue style, or overlay placement differs.

The **default** profile exists from the first run. You can rename it, create new
profiles, or duplicate an existing one.

## What belongs to a profile

| Per profile | Global |
|---|---|
| Subtitle region and cutouts | Capture permission and game monitor |
| Source and target language | Translation provider, endpoint, and key |
| Game notes and translation style | OCR models and engine paths |
| Advance mode and text reveal | Capture FPS |
| Adaptive OCR switch | Pipeline timings |
| Custom OCR filter patterns | Font, colors, panel width, and other appearance |
| Overlay mode, placement, gap, manual coordinates | Interface language |
| Setup confirmations for region and languages | Tray and single-instance behavior |

The profile files never contain credentials. The provider key stays in the
global configuration or the environment.

## Switching profiles

The active profile is shown in the settings toolbar and marked by `overglot
profiles`. Switch in any of these ways:

- Choose a profile from the toolbar switcher in the settings window.
- Choose **Profiles** in the tray menu.
- Run `overglot profile NAME`.
- Use `overglot launch --profile NAME -- %command%` to activate a profile and
  launch a game together.

Switching applies the profile's region, languages, overlay placement, and other
per-profile values immediately. The current dialogue session is reset, the
overlay is recreated, and in-flight translations belong to the old session. The
translation cache is kept, so repeated lines can still be served from cache.

## Creating and editing profiles

On the **Profiles** page:

- **Create** adds a profile and asks for its subtitle region and language pair.
- **Duplicate** copies the selected profile, including its region and language
  confirmations.
- **Rename** changes the display name; the on-disk slug may change.
- **Delete** removes the selected profile. The **default** profile cannot be
  deleted; at least one profile remains.
- The **Adaptive OCR** switch is stored per profile and is on when unset.

A new profile does not repeat the global setup steps. Capture permission,
credentials, models, and global settings are shared. It does ask for the region
and language pair because those are game-specific.

## Game notes and style

**Game notes** are free-form context sent to instruction-capable providers
(OpenAI-compatible and Ollama). Use them for character names, setting, tone, or
terms that the model should keep consistent. Notes are not sent to plain-text
engines such as DeepL or Google.

**Translation style** shapes the prompt for instruction-capable providers. The
available styles are Neutral, Gangster, Fantasy, Sci-Fi, Horror, Military,
Historical, Anime, Comedy, Noir, Western, Post-apocalyptic, Superhero, and
Steampunk. The style is a hint, not a guarantee, and has no effect on plain-text
engines.

## Region and languages per game

The profile remembers the subtitle rectangle and cutouts, the source language
mode, and the target language. The **Setup** checklist asks for confirmation
once per profile. If you change the region or language pair later, confirm the
pair again so Overglot knows the new combination was reviewed.

[Region picker](region-picker.md) describes the on-screen controls. If you move
the game to another monitor, the portal grant must be renewed; profiles do not
change the captured monitor by themselves.

## Overlay behavior per profile

The **Overlay** page stores the mode (**Panel** or **In place**), placement
(**Below**, **Above**, **Overlay**, or **Manual**), gap, and manual coordinates
in the active profile. Appearance — font, size, width, colors, padding, corner
radius, and history line counts — is global and applies to every profile.

This separation lets one game use a large cinematic panel and another use
compact in-place cards without rebuilding the whole look.

## Profile storage and migration

Profiles are TOML files under the XDG configuration directory. A version 1
configuration is migrated automatically: its settings become the **default**
profile, and the original file is kept as `config.toml.v1.bak`. See
[Configuration](configuration.md#files-and-migration) for paths, permissions,
and the migration details.

Deleting a profile removes its file. It does not remove the translation cache,
models, or the global configuration.
