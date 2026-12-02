# Settings

The settings window is the main control surface for capture, translation,
profiles, and the overlay. Open it with:

- the tray menu → **Settings…**;
- `overglot settings`;
- the settings button in the setup checklist.

The window is 1280x860 by default and can shrink to 860x620. Closing it does not
stop capture, translation, or the tray. The pipeline runs as a separate process
and keeps working.

## Window layout

The sidebar has these pages:

- **Overview**
- **Profiles**
- **Translation**
- **Capture**
- **Overlay**
- **Advanced**
- **Setup** — visible while the checklist is incomplete.

Press **Ctrl+1** … **Ctrl+7** to switch pages.

The toolbar shows:

- the current pipeline state;
- an autosave indicator;
- the active profile switcher;
- a pause/resume button;
- **More**, with **Open config folder** and **Quit**.

Changes save automatically after 500 ms. There is no **Apply** button. If a
value is invalid, the field shows an error and the window refuses to close until
it is fixed or reverted; the previous configuration file is not overwritten with
invalid data.

## Overview

The Overview page answers “is it working?”:

- a status card: **Ready to translate**, **Translation is running**,
  **Translation is paused**, **Needs attention**, **Overglot is not running**, or
  **Connecting capture**;
- live metrics such as captured FPS and translation activity;
- a translation summary with the current provider and language pair;
- the global **Interface language** selector: **System**, **Russian**, or
  **English**;
- warnings for missing models, a revoked grant, a calibration problem, or an
  invalid backend.

The interface language applies immediately to the settings window, tray, setup
checklist, and user-facing error messages. Logs and raw technical details stay
in English.

## Profiles

The Profiles page creates and manages game profiles. It shows the active profile
and lets you create, duplicate, rename, delete, and switch profiles. The
**Adaptive OCR** switch is stored per profile. It is on by default; turning it
off restores fixed-cadence OCR and is the high-CPU choice.

See [Profiles](profiles.md) for the per-profile/global split and the switching
behavior.

## Translation

The Translation page has two columns:

- **Left:** source and target language, translation style, previous context
  lines, and **Game notes**.
- **Right:** the ordered translation engine chain and the selected engine's
  settings.

The chain is tried in order. The first engine is the primary one. Use **Add
engine**, **Enable**/**Disable**, and **Make primary** to change it. All attempts
for one line share the overall timeout.

Provider credentials are global. The key field is masked. The environment
variables `OVERGLOT_TRANSLATION_API_KEY` and legacy `DEEPSEEK_API_KEY` override
the stored key.

[Translation](translation.md) describes each engine, prompts, streaming, and
fallbacks.

## Capture

The Capture page contains:

- the capture permission status and **Request capture**;
- the **Game monitor** selector;
- **Subtitle region** with **Select on screen…** and a summary of saved
  cutouts;
- **Frames per second** (1–10, default 4);
- OCR model status with **Download / repair** and **Remove models**;
- the OCR engine and tuning summary.

Changing the explicit game monitor stops the current stream and clears the
grant, because the old portal token belongs to the previous monitor. Selecting
the same monitor or **Auto** keeps the session.

Changing FPS restarts the GStreamer child with the new rate; the portal session
itself is kept. Region changes apply immediately and reset the pipeline.

See [Capture](capture.md) and [Region picker](region-picker.md).

## Overlay

The Overlay page controls how translations look and where they appear:

- **Mode: Panel** or **In place**.
- **Placement: Below**, **Above**, **Overlay**, or **Manual**.
- **Gap** and manual X/Y coordinates for the manual placement.
- **Presets:** Default, Cinema, Compact, High contrast. Presets change
  appearance, not position.
- **Position:** open the fullscreen positioning session, or reset the profile's
  saved manual position.
- **Text:** font family, size, alignment (left, center, right), text color.
- **Panel:** width, background color, padding, corner radius.
- **History:** previous lines and lines per entry.
- **Pending:** placeholder style — source text, dots, or none.
- **Behavior:** advance mode, text reveal, in-place previous-phrase options, and
  line grouping.

A live preview shows the result. Moving the panel on screen uses a fullscreen
session: drag the panel, press **Enter** or double-click to save, or **Esc** or
right-click to cancel.

When the pending placeholder is **none** and no other entry is visible, the
preview shows a sample translation so you can still inspect the text settings.
The live panel stays blank until the translation arrives.

In-place mode has no placement, gap, history, or pending slots. It draws opaque
cards over the recognized subtitle blocks and requires KWin capture exclusion.
If exclusion is unavailable, Overglot shows no in-place content and reports the
error; switch back to Panel and use Below or Above for a setup without exclusion.

**Line grouping** decides how stacked OCR lines share a card. **Nearby lines**
merges any vertically adjacent lines, even a name or answer choices. **Shared
background** merges only lines on one visible plate, so separate bubbles and a
name tab keep their own cards. The default is Shared background; the choice is
saved in the active profile.

See [Overlay](overlay.md) for the rendering behavior and limits.

## Advanced

Advanced exposes settings that most users do not need:

- capture and overlay backends;
- pipeline settle, growth, similarity, linger, and minimum text length;
- OCR confidence, minimum characters, and thread count;
- custom OCR filter patterns — one regular expression per line, up to 64
  patterns of 512 characters;
- static-content idle thresholds and sampling intervals;
- diagnostics counters;
- the configuration folder path.

Invalid values fall back to defaults with a warning. A regex is applied to OCR
lines for this profile; use `(?i)` for case-insensitive matching. Test a pattern
against a real subtitle before relying on it.

## Setup

Setup appears while the first-run checklist is incomplete and disappears when
all five items are ready. If an item becomes unavailable later — models removed,
grant revoked, region reset, or an invalid provider — Setup returns and the
pipeline waits.

See [First run](first-run.md) for the checklist itself.

## Tray and single instance

The first Overglot process owns the tray icon, capture, and overlay. A second
`overglot` or `overglot settings` process forwards the supported commands to the
first one through the control socket. A stale socket is replaced automatically.

If no StatusNotifierItem host is available, the tray icon is absent; settings
still works through `overglot settings`. The settings window itself does not
depend on the tray.

## Configuration folder

Use **More → Open config folder** to open the directory containing
`config.toml` and `profiles/`. The exact paths, file permissions, and every key
are listed in [Configuration](configuration.md).
