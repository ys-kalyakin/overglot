[English](README.md) | [Русский](README.ru.md)

# Overglot

Real-time subtitle translation overlay for games on **KDE Plasma Wayland**.

Overglot captures one monitor through the XDG Desktop Portal, recognizes
Japanese or English subtitles locally with PP-OCRv6, translates them through an
OpenAI-compatible API, GigaChat, a local Ollama server, DeepL, Google, or
offline Bergamot, and draws a click-through overlay above the game. It supports panel
and in-place modes, per-game profiles, and an English/Russian interface.

**Documentation:** <https://ys-kalyakin.github.io/overglot/> (English and
Russian) · **Releases:** <https://github.com/ys-kalyakin/overglot/releases> ·
**Issues:** <https://github.com/ys-kalyakin/overglot/issues>

## Example

| Original | Overglot |
| --- | --- |
| ![Persona 3 Reload original screenshot](https://ys-kalyakin.github.io/overglot/assets/persona-3-reload-night.jpg) | ![Persona 3 Reload with an in-place Russian translation](https://ys-kalyakin.github.io/overglot/assets/persona-3-reload-night-translated.jpg) |

Japanese → Russian, in-place overlay rendered by Overglot. [More examples](https://ys-kalyakin.github.io/overglot/#examples).

*Persona 3 Reload screenshot © Atlus/SEGA. Overglot is not affiliated with or
endorsed by Atlus/SEGA; the screenshot will be removed on request.*

## Requirements

- KDE Plasma **6.7+** on Wayland (validated on Plasma 6.8.3).
- XDG Desktop Portal with the KDE ScreenCast backend, PipeWire 1.x, and
  GStreamer 1.24+ with `pipewiresrc`, `videorate`, `videoconvert`, and `fdsink`.
- A Japanese font such as Noto Sans CJK JP and a Cyrillic-capable UI font.
- A translation provider: an API key, a GigaChat authorization key, a local
  OpenAI-compatible endpoint, or offline Bergamot.

GNOME, wlroots compositors, X11, HDR, Gamescope/Steam Deck, and multiple
translation regions are **not** supported.

## Install

The installer downloads the latest release, verifies its SHA-256 checksum, and
unpacks it into `~/.local`:

```sh
wget -qO- https://raw.githubusercontent.com/ys-kalyakin/overglot/main/install.sh | sh
```

Set `PREFIX` to install elsewhere or `VERSION` to pin a release:

```sh
wget -qO- https://raw.githubusercontent.com/ys-kalyakin/overglot/main/install.sh | PREFIX=$HOME/.local sh
wget -qO- https://raw.githubusercontent.com/ys-kalyakin/overglot/main/install.sh | VERSION=0.1.0 sh
```

For the manual archive or portable binary, see
[Releases](https://github.com/ys-kalyakin/overglot/releases). Runtime package
lists and other installation details are in the
[installation guide](https://ys-kalyakin.github.io/overglot/en/installation.html).

Make sure `~/.local/bin` is on `PATH`, then run `overglot`.

## Quick start

1. Start Overglot. The first launch opens the **Setup** checklist.
2. Grant capture for the game monitor.
3. Select the subtitle region on screen.
4. Confirm the language pair and choose a translation provider.
5. Download the OCR models (about 31 MB), launch the game, and play.

The overlay appears once a line is recognized. Profiles can activate a game and
start Overglot in one step:

```sh
overglot launch --profile "Elden Ring" -- %command%
```

## Build from source

Requirements: Linux x86_64, Rust **1.91+**, `clang`, `mold`, `pkg-config`, and
Wayland/X11/EGL development headers. GStreamer development headers are not
needed.

```sh
./scripts/fetch-lexicon.sh
cargo build --release --locked -p overglot-app
packaging/install.sh
```

For a development run, use `cargo run -p overglot-app`. Distro-specific build
packages are in the
[installation guide](https://ys-kalyakin.github.io/overglot/en/installation.html).

## Privacy

Only recognized text leaves the machine, and only when translation requires it.
Images are never encoded, attached, or uploaded. The translation cache and
profiles are local; history is memory-only. There is no telemetry or crash
upload. See the
[privacy guide](https://ys-kalyakin.github.io/overglot/en/privacy.html).

## Status

The MVP is code-complete; live end-to-end validation is ongoing. One monitor and
one subtitle region are supported at a time. Fractional scaling is approximated
by the nearest integer buffer scale.

## License

Overglot is free software under the **MIT OR Apache-2.0** license. See
[LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
