# Proposal

## Why

A tagged release already publishes an archive with the binary, desktop entry,
and icon, but trying Overglot means extracting the archive into `~/.local` and
putting `~/.local/bin` on `PATH`. The application binary itself needs only
`libxkbcommon` and the standard C library at link time, so a single downloadable
executable can start with one download, `chmod +x`, and `./overglot` — no
installer, no archive extraction, and no FUSE runtime.

## What Changes

- The release workflow SHALL publish a stripped standalone executable
  `overglot-<version>-x86_64-unknown-linux-gnu` next to the existing
  `overglot-<version>-x86_64-unknown-linux-gnu.tar.gz`. Both come from the same
  tagged build.
- `SHA256SUMS` SHALL list both downloadable assets.
- The executable SHALL be smoke-tested with `--version` before it is published.
- The English and Russian README files and installation guides SHALL document
  both download paths and state that the standalone executable has no desktop
  entry, icon, or menu integration; the archive remains the install path for
  those.
- The archive remains the recommended path for normal desktop use, and the
  standalone executable is for a quick run or a portable checkout.
- Non-goals: AppImage, Flatpak, and bundled runtime dependencies. The executable
  still uses the host's XDG Desktop Portal, PipeWire, GStreamer, fonts, and
  OpenGL/EGL drivers.

## Capabilities

### New Capabilities

- `release-distribution`: downloadable prebuilt release assets for Linux
  x86_64, their integrity checksums, and the documented difference between the
  installable archive and the portable executable.

### Modified Capabilities

None. Application behavior, configuration, and runtime dependencies are
unchanged.

## Impact

- `.github/workflows/release.yml`: strip the staged binary, copy it to the
  release assets, extend `SHA256SUMS`, and smoke-test the executable.
- `README.md`, `README.ru.md`, `docs/book/en/src/installation.md`, and
  `docs/book/ru/src/installation.md`: document the portable download and its
  limits.
- `packaging/README.md`: describe the release assets if its install layout is
  affected.
- No Rust code, workspace dependencies, configuration schema, or runtime
  behavior changes.
