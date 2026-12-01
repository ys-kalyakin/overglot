[English](README.md) | [Русский](README.ru.md)

# Overglot

Real-time subtitle translation overlay for games on **KDE Plasma Wayland**.

Overglot captures one monitor through the XDG Desktop Portal, recognizes
Japanese or English subtitles locally with PP-OCRv6, translates them through an
OpenAI-compatible API, a local Ollama server, DeepL, Google, or offline
Bergamot, and draws a click-through panel above the game.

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

## Features

- **Local OCR.** PP-OCRv6 small recognizes Japanese and English on the CPU.
  Captured frames never leave the machine.
- **Streaming translations.** Provisional text appears while the provider is
  still replying; the final translation replaces it.
- **Panel and in-place modes.** Use a fixed-width dialogue panel below, above,
  over, or manually placed in the game, or cover the source subtitle cards in
  place while filtered HUD blocks are skipped. Cards grow under long translations
  within the captured region. In-place grouping can follow the shared background,
  keeping names and answer choices as separate cards.
- **Per-game profiles.** Each profile has its own region, language pair, game
  notes, translation style, and overlay placement.
- **Dialogue-aware filtering.** Duplicate OCR boxes, transient lines, HUD noise,
  and implausible English strings are suppressed before translation in both
  overlay modes.
- **History reader.** Review the last 200 translated lines without leaving the
  game.
- **English and Russian interface.**
- **No telemetry.** No analytics, crash uploads, or screenshots.

## Supported environment

- KDE Plasma **6.7+** on Wayland (validated on Plasma 6.8.3, KWin 6.8.3,
  Fedora 45).
- XDG Desktop Portal with the KDE ScreenCast backend.
- PipeWire 1.x and GStreamer 1.24+ with `pipewiresrc`, `videorate`,
  `videoconvert`, and `fdsink`; `gst-launch-1.0` must be on `PATH`.
- Noto Sans CJK JP (or another Japanese font) and a Cyrillic-capable UI font.
- Working OpenGL/EGL drivers for the settings window.
- A translation provider: an API key, a local OpenAI-compatible endpoint, or
  offline Bergamot.

GNOME, wlroots compositors, X11, HDR, Gamescope/Steam Deck, and multiple
translation regions are **not** supported.

## Install from a release

The installer downloads the latest release, verifies its SHA-256 checksum, and
unpacks it into `~/.local`:

```sh
wget -qO- https://raw.githubusercontent.com/ys-kalyakin/overglot/main/install.sh | sh
```

Set `PREFIX` to install elsewhere or `VERSION` to pin a release:

```sh
wget -qO- https://raw.githubusercontent.com/ys-kalyakin/overglot/main/install.sh | VERSION=0.1.0 sh
```

Or install manually: download `overglot-<version>-x86_64-unknown-linux-gnu.tar.gz`
and `SHA256SUMS` from [Releases](https://github.com/ys-kalyakin/overglot/releases),
verify the archive, and extract it into `~/.local`:

```sh
sha256sum --check --ignore-missing SHA256SUMS
tar -C ~/.local -xf overglot-<version>-x86_64-unknown-linux-gnu.tar.gz
```

The archive contains `bin/` and `share/`: the binary, desktop entry, icon,
README, third-party notices, and license files. Make sure `~/.local/bin` is on
`PATH`, then run:

```sh
overglot
```

### Portable executable

To run Overglot without installing it, download
`overglot-<version>-x86_64-unknown-linux-gnu` and `SHA256SUMS`, verify the
checksum, make the file executable, and run it:

```sh
sha256sum --check --ignore-missing SHA256SUMS
chmod +x overglot-<version>-x86_64-unknown-linux-gnu
./overglot-<version>-x86_64-unknown-linux-gnu
```

It needs the same runtime packages listed below and glibc 2.39 or newer
(Ubuntu 24.04+, Debian 13+, Fedora 40+). It does not install a desktop entry,
icon, or menu item; use the archive when you want desktop integration.

Runtime packages:

| Distribution | Packages |
|---|---|
| Fedora | `pipewire xdg-desktop-portal xdg-desktop-portal-kde gstreamer1 gstreamer1-plugins-base gstreamer1-plugin-pipewire google-noto-sans-cjk-jp-fonts` |
| Debian/Ubuntu | `pipewire xdg-desktop-portal xdg-desktop-portal-kde gstreamer1.0-tools gstreamer1.0-plugins-base gstreamer1.0-pipewire fonts-noto-cjk` |
| Arch | `pipewire xdg-desktop-portal xdg-desktop-portal-kde gstreamer gst-plugins-base gst-plugin-pipewire noto-fonts-cjk` |

## Build from source

Requirements: Linux x86_64, Rust **1.91+** with Cargo (edition 2024), `clang`,
`mold`, `pkg-config`, and Wayland/X11/EGL development headers. No GStreamer
development headers are needed; capture runs `gst-launch-1.0` as a child process.

On Fedora:

```sh
sudo dnf install clang mold pkgconf-pkg-config wayland-devel \
    libxkbcommon-devel mesa-libEGL-devel mesa-libGL-devel libX11-devel \
    libXcursor-devel libXrandr-devel libXi-devel libXinerama-devel
```

On Debian/Ubuntu:

```sh
sudo apt install clang mold pkg-config libwayland-dev libxkbcommon-dev \
    libegl1-mesa-dev libgl1-mesa-dev libx11-dev libxcursor-dev \
    libxrandr-dev libxi-dev libxinerama-dev
```

Build and test from the repository root:

```sh
# Fetch the English dictionary used by the OCR filter tests.
./scripts/fetch-lexicon.sh

cargo check --workspace --locked
cargo test --workspace --locked

# Build the application.
cargo build --release --locked -p overglot-app

# Install into ~/.local.
packaging/install.sh
```

For a development run without installing:

```sh
cargo run -p overglot-app
```

## Quick start

1. Start Overglot. The first launch opens the **Setup** checklist.
2. Grant capture for the game monitor.
3. Select the subtitle region on screen.
4. Confirm the language pair.
5. Choose a translation provider and enter a key if required.
6. Download the OCR models (about 31 MB).
7. Launch the game and play. The overlay appears once a line is recognized.

Until all checklist items are complete, the pipeline stays idle. A
credential-free local endpoint completes the provider step without a key.

Profiles can activate a game and start Overglot in one step:

```sh
overglot launch --profile "Elden Ring" -- %command%
```

## Commands

| Command | What it does |
|---|---|
| `overglot` | Start the pipeline, overlay, and tray |
| `overglot settings` | Open the settings window |
| `overglot capture` | Ask a running instance to start capture |
| `overglot pick-region` | Open the fullscreen region picker |
| `overglot history` | Open or close the translation-history reader |
| `overglot profiles` | List profiles and mark the active one |
| `overglot profile NAME` | Activate a profile in a running instance |
| `overglot launch --profile NAME -- %command%` | Activate a profile and launch a game |

The first instance owns capture and the overlay. Later commands are forwarded
to it through a single-instance socket.

## Privacy

Only recognized text leaves the machine, and only when translation requires it.
The request can include the subtitle text, the target language, game notes, and
up to the configured number of previous lines. Images are never encoded,
attached, or uploaded.

- OpenAI-compatible and Ollama requests include notes, context, and style.
- DeepL and Google receive text only; Bergamot runs offline.
- The translation cache and profiles are local, owner-only files.
- The 200-line history is memory-only and is cleared on exit or profile switch.
- There is no telemetry, analytics, or crash upload.

See the [privacy guide](https://ys-kalyakin.github.io/overglot/en/privacy.html)
for the complete data flow.

## Status and limitations

The MVP is code-complete; live end-to-end validation on the reference KDE
machine is still in progress. Capture, OCR, translation, the overlay, settings,
profiles, and the tray are implemented.

Known limits:

- One monitor and one subtitle region at a time.
- KDE Plasma Wayland only; no GNOME, wlroots, X11, HDR, Gamescope, or Steam Deck.
- Fractional scaling is approximated by the nearest integer buffer scale, so
  the overlay can look slightly soft at 150% or 175%.
- Multi-monitor and 150%/200% manual verification are still pending.
- The PP-OCRv6 model license review is pending for bundled packages.

## Documentation

The full guide is published at
<https://ys-kalyakin.github.io/overglot/> with a language selector and light/dark
themes. It covers installation, first run, usage, profiles, overlay, history,
region selection, settings, configuration, translation, OCR, capture, privacy,
performance, and troubleshooting.

## License

Overglot is free software under the **MIT OR Apache-2.0** license. See
[LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
