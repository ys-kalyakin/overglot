# Packaging

The install layout follows the XDG base directory specification:

| Path | Content |
|---|---|
| `$PREFIX/bin/overglot` | Application binary |
| `$PREFIX/share/applications/overglot.desktop` | Desktop entry |
| `$PREFIX/share/icons/hicolor/scalable/apps/overglot.svg` | Icon |
| `$XDG_CONFIG_HOME/overglot/config.toml` | User config (created on first save, mode 0600) |
| `$XDG_DATA_HOME/overglot/models` | Verified OCR models |
| `$XDG_RUNTIME_DIR/overglot/control.sock` | Single-instance control socket |

Build and install into the user prefix:

```sh
cargo build --release
packaging/install.sh
```

`PREFIX`, `BINDIR`, and `DATADIR` can be overridden. `BINARY` selects a
different built binary.

Runtime dependencies are documented in [../docs/capture.md](../docs/capture.md)
and summarized here:

- PipeWire and `xdg-desktop-portal` with the KDE ScreenCast backend.
- GStreamer (`gst-launch-1.0`, `pipewiresrc`, `videorate`, `videoconvert`,
  `fdsink`).
- A Wayland session with `zwlr_layer_shell_v1` (KDE Plasma 6.7+).
- Network access only for DeepSeek translation and the one-time OCR model
  download.

The app finds models in `$XDG_DATA_HOME/overglot/models/ppocrv6` (or the
packaged system path when one is added) and reads the config from
`$XDG_CONFIG_HOME/overglot/config.toml`. Missing models keep OCR disabled until
the user downloads them from the settings window.
