# Overglot

Overglot is a real-time subtitle overlay for games running on **KDE Plasma
Wayland**. It captures one monitor through the XDG Desktop Portal, recognizes
Japanese or English subtitles locally, translates them with a provider of your
choice, and draws a click-through dialogue panel above the game.

Nothing is sent anywhere except the text that is actually translated. The
captured image never leaves your machine.

## What it does

1. The XDG Desktop Portal shares the game monitor as a video stream.
2. The subtitle region you selected is cropped and passed to PP-OCRv6, a local
   OCR engine that supports Japanese and English.
3. Recognized lines are filtered, grouped, and translated through an
   OpenAI-compatible API, GigaChat, a local Ollama server, DeepL, Google Translate, or an
   offline Bergamot engine.
4. The translation appears in a passive overlay panel, or directly over the
   recognized text in **In place** mode.

The overlay never takes mouse or keyboard input. The game keeps focus while you
play.

## Features

- **Local OCR.** PP-OCRv6 small runs on your CPU. Models are downloaded once and
  verified by size and SHA-256.
- **Streaming translations.** With a streaming provider, provisional text
  appears while the rest of the reply is still arriving.
- **Panel and in-place modes.** Keep a fixed-width dialogue panel below, above,
  or over the game, place it manually, or cover the original subtitle cards in
  place.
- **Per-game profiles.** Each profile stores its own region, language pair,
  game notes, translation style, and overlay behavior.
- **Dialogue-aware filtering.** Duplicate OCR boxes, transient lines, HUD noise,
  and implausible English strings are suppressed before translation.
- **History reader.** Review the last 200 translated lines without leaving the
  game, then close the reader and continue.
- **Bilingual interface.** The app interface is available in English and
  Russian.
- **No telemetry.** No analytics, crash uploads, or screenshots.

## Supported environment

Overglot targets KDE Plasma on Wayland:

- KDE Plasma **6.7+** with KWin (validated on Plasma 6.8.3, Fedora 45).
- XDG Desktop Portal with the KDE ScreenCast backend.
- PipeWire 1.x and GStreamer 1.24+ with the PipeWire source plugin.
- A Japanese font such as Noto Sans CJK JP, plus a Cyrillic-capable UI font.
- Working OpenGL/EGL drivers for the settings window.
- A translation provider: an API key, a local OpenAI-compatible endpoint, or
  the offline Bergamot engine.

GNOME, wlroots compositors, X11, HDR, Gamescope/Steam Deck, and multiple
translation regions are not supported.

## Project status

The MVP is code-complete. Capture, OCR, translation, the overlay, the pipeline,
settings, profiles, and the tray are implemented. Live end-to-end validation on
the reference KDE machine is still in progress, and the limitations listed in
[Privacy](privacy.md) and [Troubleshooting](troubleshooting.md) apply.

## Where to go next

- [Installation](installation.md) — install a release or build from source.
- [First run](first-run.md) — complete the setup checklist.
- [Using Overglot](usage.md) — playing, dialogue modes, and commands.
- [Configuration](configuration.md) — every setting and default.

Project links: [GitHub repository](https://github.com/ys-kalyakin/overglot),
[releases](https://github.com/ys-kalyakin/overglot/releases), and
[issues](https://github.com/ys-kalyakin/overglot/issues).

Overglot is free software under the MIT OR Apache-2.0 license.
