# Installation

Overglot ships as a prebuilt archive and a standalone executable for Linux
x86_64 and can also be built from source. The archive installs into a user
prefix, normally `~/.local`; the executable runs in place. Both keep their data
under the XDG directories.

## Requirements

Runtime:

- KDE Plasma **6.7+** on Wayland, with KWin.
- `xdg-desktop-portal` and the KDE ScreenCast backend
  (`xdg-desktop-portal-kde`).
- PipeWire 1.x.
- GStreamer 1.24+ with `pipewiresrc`, `videorate`, `videoconvert`, and `fdsink`.
  The `gst-launch-1.0` command must be on `PATH`.
- Noto Sans CJK JP (or another Japanese font) and a Cyrillic-capable UI font.
- OpenGL/EGL drivers for the settings window.

Package names by distribution:

| Distribution | Packages |
|---|---|
| Fedora | `pipewire xdg-desktop-portal xdg-desktop-portal-kde gstreamer1 gstreamer1-plugins-base gstreamer1-plugin-pipewire google-noto-sans-cjk-jp-fonts` |
| Debian/Ubuntu | `pipewire xdg-desktop-portal xdg-desktop-portal-kde gstreamer1.0-tools gstreamer1.0-plugins-base gstreamer1.0-pipewire fonts-noto-cjk` |
| Arch | `pipewire xdg-desktop-portal xdg-desktop-portal-kde gstreamer gst-plugins-base gst-plugin-pipewire noto-fonts-cjk` |

Verify the capture pieces before the first run:

```sh
gst-launch-1.0 --version
gst-inspect-1.0 pipewiresrc
gst-inspect-1.0 fdsink
```

## Install a release

The installer downloads the latest release, verifies its SHA-256 checksum, and
unpacks it into `~/.local`:

```sh
wget -qO- https://raw.githubusercontent.com/ys-kalyakin/overglot/main/install.sh | sh
```

Set `PREFIX` to install elsewhere or `VERSION` to pin a release:

```sh
wget -qO- https://raw.githubusercontent.com/ys-kalyakin/overglot/main/install.sh | VERSION=0.2.0 sh
```

Or install manually: download
`overglot-<version>-x86_64-unknown-linux-gnu.tar.gz` and `SHA256SUMS` from
[Releases](https://github.com/ys-kalyakin/overglot/releases), verify the archive,
and extract it into `~/.local`:

```sh
sha256sum --check --ignore-missing SHA256SUMS
tar -C ~/.local -xf overglot-<version>-x86_64-unknown-linux-gnu.tar.gz
```

The archive contains `bin/` and `share/`: the binary, desktop entry, icon,
README, third-party notices, and license files. Make sure `~/.local/bin` is on
`PATH`:

```sh
export PATH="$HOME/.local/bin:$PATH"
overglot
```

If the desktop icon is missing right after installation, log out and back in
once, or restart Plasma. KDE caches application icons.

### Portable executable

To run Overglot without installing it, download
`overglot-<version>-x86_64-unknown-linux-gnu` and `SHA256SUMS`, verify the
checksum, make the file executable, and run it:

```sh
sha256sum --check --ignore-missing SHA256SUMS
chmod +x overglot-<version>-x86_64-unknown-linux-gnu
./overglot-<version>-x86_64-unknown-linux-gnu
```

The executable is built on Ubuntu 24.04, so it needs glibc 2.39 or newer
(Ubuntu 24.04+, Debian 13+, Fedora 40+) and the runtime packages listed above.
It does not install a desktop entry, icon, or menu item; use the archive for
desktop integration. Configuration, downloaded models, and the translation cache
still live in the XDG directories, shared with an installed copy.

## Build from source

Build prerequisites:

- Linux x86_64.
- Rust **1.91+** with Cargo. The workspace uses Rust edition 2024.
- `clang`, `mold`, `pkg-config`, and Wayland/X11/EGL development headers.
  `.cargo/config.toml` links with clang and mold; install them or remove that
  configuration locally.
- No GStreamer development headers are needed: Overglot runs `gst-launch-1.0`
  as a child process.

Fedora:

```sh
sudo dnf install clang mold pkgconf-pkg-config wayland-devel \
    libxkbcommon-devel mesa-libEGL-devel mesa-libGL-devel libX11-devel \
    libXcursor-devel libXrandr-devel libXi-devel libXinerama-devel
```

Debian/Ubuntu:

```sh
sudo apt install clang mold pkg-config libwayland-dev libxkbcommon-dev \
    libegl1-mesa-dev libgl1-mesa-dev libx11-dev libxcursor-dev \
    libxrandr-dev libxi-dev libxinerama-dev
```

Build and test from the repository root:

```sh
# Fetch the dictionary used by the English OCR filter tests.
./scripts/fetch-lexicon.sh

cargo check --workspace --locked
cargo test --workspace --locked

# Build the application.
cargo build --release --locked -p overglot-app
```

Install the binary, desktop entry, icon, and documentation into `~/.local`:

```sh
packaging/install.sh
```

`PREFIX`, `BINDIR`, `DATADIR`, `DOCDIR`, and `BINARY` can be overridden. Run the
installer again after changing the desktop entry or icon.

To run a development build without installing:

```sh
cargo run -p overglot-app
```

## First start

The first start opens the settings window on the **Setup** checklist. Until
capture permission, the subtitle region, the language pair, a translation
provider, and the OCR models are ready, the pipeline stays idle. Follow
[First run](first-run.md) to complete the checklist.

## Update and remove

To update, quit Overglot and extract the new release archive over the old one.
Configuration and downloaded models are kept.

To remove the installed files:

```sh
rm -f ~/.local/bin/overglot
rm -f ~/.local/share/applications/overglot.desktop
rm -f ~/.local/share/icons/hicolor/scalable/apps/overglot.svg
rm -rf ~/.local/share/doc/overglot
```

Remove `~/.config/overglot`, `~/.local/share/overglot`, and
`~/.cache/overglot` only if you also want to delete profiles, models, and the
translation cache.
