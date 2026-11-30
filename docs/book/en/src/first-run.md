# First run

Overglot has no configuration and no OCR models on the first launch. Instead of
starting capture immediately, it opens the settings window on the **Setup**
checklist. The pipeline stays idle until every required item is ready.

## The setup checklist

The checklist has five items:

1. **Capture permission.**
2. **Subtitle region.**
3. **Language pair.**
4. **Translation provider.**
5. **OCR models.**

Complete them in any order. A green check appears when an item is ready.

### 1. Grant capture permission

Open the **Capture** page and press **Request capture**. KDE shows its system
ScreenCast dialog. Choose the monitor where the game runs and allow sharing.

- Overglot asks for a monitor, never for a screen area, so the dialog does not
  reopen for every region change.
- The permission is remembered with a portal restore token. A new dialog may
  still appear after a compositor update, a monitor change, or a revoked grant.
- If several monitors are connected, set **Game monitor** in the Capture page
  first. Selecting a different explicit monitor later stops the stream and
  requires a fresh grant.
- The capture permission is global. It is not stored per game profile.

If the dialog was dismissed, capture stays stopped. Press **Request capture**
again.

### 2. Choose the subtitle region

Press **Select on screen…** on the Capture page or in the checklist. Overglot
opens a fullscreen picker on the game monitor:

- Drag with the left button to draw the subtitle rectangle.
- Hold **Shift** and drag from an edge of the rectangle to mask a fixed HUD
  element with a cutout.
- Press **Enter** or double-click to save.
- Press **Esc** or right-click to cancel.

The picker dims the live game but does not take a screenshot. The saved
rectangle is stored as fractions of the output, so it survives resolution and
scale changes. See [Region picker](region-picker.md) for the full control set.

### 3. Confirm the language pair

Choose the source language — **Auto**, Japanese, or English — and the target
language. Press **Confirm language pair** so Overglot knows the pair was reviewed
for this profile. **Auto** detects Japanese from kana or CJK characters and
otherwise uses English.

The language pair and the confirmed region belong to the active game profile.
Switching profiles applies their values immediately.

### 4. Choose a translation provider

Open the **Translation** page. The default is the **DeepSeek** preset with the
`deepseek-flash` model. Enter an API key, or choose another option:

- **DeepSeek** — the default OpenAI-compatible endpoint.
- **Generic OpenAI-compatible** — any compatible chat endpoint and model.
- **Ollama** — a local server at `http://127.0.0.1:11434`; no key is needed.
- **DeepL**, **Google Translate** — plain-text translation engines.
- **Bergamot** — fully offline after the engine and a language package are
  downloaded from the settings window.

For a local endpoint that does not require a key, disable **API key required**
and leave the key empty. The environment variables
`OVERGLOT_TRANSLATION_API_KEY` and the legacy `DEEPSEEK_API_KEY` take precedence
over the key stored in the configuration.

The provider configuration is global. Game notes and the translation style are
per profile.

### 5. Download the OCR models

Press **Download / repair** on the Capture page. Overglot downloads the PP-OCRv6
small detection and recognition models (about 31 MB), verifies their size and
SHA-256, and installs them under the XDG data directory.

The English dictionary used by the gibberish filter is downloaded separately on
first start (about 187 KB). If it is unavailable, the filter fails open and the
download is retried on the next start.

**Download / repair** also repairs partial or corrupt models and verifies an
existing installation. Do not start a game while the models are downloading if
you want the first line to be recognized immediately.

## When setup is complete

When all five items are ready, the Setup page disappears and the pipeline starts
automatically. The tray icon shows the current state: **Capturing**,
**Translating**, **Showing translation**, **Paused**, **Idle**, or **Error**.

If an item becomes unavailable later — models are removed, the grant is
revoked, the region is reset, or the provider configuration becomes invalid —
the Setup checklist returns and the pipeline waits again.

## Profiles and setup

A new profile asks only for its region and language pair; capture permission,
credentials, models, and global settings are shared. Duplicating a profile
copies its region and language confirmations.

The interface language is a global setting on the **Overview** page. Changing it
applies immediately to the settings window, tray, setup checklist, and error
messages. See [Settings](settings.md) for the complete window map.

## If something does not work

- No capture dialog: check the XDG portal and the KDE ScreenCast backend; see
  [Capture](capture.md).
- The picker does not open: on-screen selection needs layer-shell and a
  pointer; see [Region picker](region-picker.md).
- The provider step does not complete: enter a key or disable the key
  requirement for a local endpoint.
- OCR stays unavailable: use **Download / repair** and check the disk path in
  [Configuration](configuration.md).
