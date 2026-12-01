# Packaging

The install layout follows the XDG base directory specification:

| Path | Content |
|---|---|
| `$PREFIX/bin/overglot` | Application binary |
| `$PREFIX/share/applications/overglot.desktop` | Desktop entry |
| `$PREFIX/share/icons/hicolor/scalable/apps/overglot.svg` | Icon |
| `$PREFIX/share/doc/overglot` | README, third-party notices, and licenses |
| `$XDG_CONFIG_HOME/overglot/config.toml` | Global config (created on first save, mode 0600) |
| `$XDG_CONFIG_HOME/overglot/profiles/<slug>.toml` | Game profiles (mode 0600; directory 0700) |
| `$XDG_DATA_HOME/overglot/models` | Verified OCR models |
| `$XDG_DATA_HOME/overglot/lexicon` | Downloaded English Hunspell dictionary |
| `$XDG_RUNTIME_DIR/overglot/control.sock` | Single-instance control socket |

## Release assets

A tagged release publishes two downloadable files from the same build:

- `overglot-<version>-x86_64-unknown-linux-gnu.tar.gz` — the staged prefix
  above. Extracting it into `~/.local` installs the binary, desktop entry, icon,
  and documentation.
- `overglot-<version>-x86_64-unknown-linux-gnu` — the stripped binary as a
  standalone executable. It runs in place and installs no desktop entry, icon,
  or menu item.

Build and install into the user prefix:

```sh
cargo build --release --locked -p overglot-app
packaging/install.sh
```

`PREFIX`, `BINDIR`, `DATADIR`, `DOCDIR`, and `BINARY` can be overridden.
`PREFIX` defaults to `$HOME/.local`. The installer copies the binary, desktop
entry, icon, README, third-party notices, and both license files.

Release builds do not need the English dictionary. The OCR crate downloads and
verifies the pinned Hunspell `en_US` archive at runtime under
`$XDG_DATA_HOME/overglot/lexicon/`; `scripts/fetch-lexicon.sh` only prepares the
archive for tests and CI. The dictionary's ESDB/SCOWL notice is in
[`../NOTICE.md`](../NOTICE.md).

The settings window identifies itself with the Wayland application id
`overglot`. Re-run `packaging/install.sh` after changing the desktop entry or
icon so the compositor can associate the window with `overglot.desktop`; a
build-tree run without the installed entry keeps the compositor's fallback
icon. The installer adds the hicolor theme index, forces the icon cache, and
rebuilds KDE's service cache. If Plasma had already cached a missing icon,
restart Plasma or log in again once after reinstalling.

The application embeds a 256×256 PNG copy of the icon for platforms that accept
a window icon directly. Regenerate it from the canonical SVG after changing the
artwork:

```sh
magick -background none packaging/icons/hicolor/scalable/apps/overglot.svg \
    -resize 256x256 crates/overglot-app/assets/overglot.png
```

Runtime dependencies are documented in
[../docs/book/en/src/capture.md](../docs/book/en/src/capture.md) and summarized
here:

- PipeWire and `xdg-desktop-portal` with the KDE ScreenCast backend.
- GStreamer (`gst-launch-1.0`, `pipewiresrc`, `videorate`, `videoconvert`,
  `fdsink`).
- A Wayland session with `zwlr_layer_shell_v1` (KDE Plasma 6.7+).
- Network access only for the configured translation provider, the one-time OCR
  model download, and the English dictionary download.

The app finds models in `$XDG_DATA_HOME/overglot/models/ppocrv6` (or the
packaged system path when one is added) and reads the config from
`$XDG_CONFIG_HOME/overglot/config.toml`. Missing models keep OCR disabled until
the user downloads them from the settings window.
