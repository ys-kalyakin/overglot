# Packaging

The install layout follows the XDG base directory specification:

| Path | Content |
|---|---|
| `$PREFIX/bin/overglot` | Application binary |
| `$PREFIX/share/applications/overglot.desktop` | Desktop entry |
| `$PREFIX/share/icons/hicolor/scalable/apps/overglot.svg` | Icon |
| `$XDG_CONFIG_HOME/overglot/config.toml` | Global config (created on first save, mode 0600) |
| `$XDG_CONFIG_HOME/overglot/profiles/<slug>.toml` | Game profiles (mode 0600; directory 0700) |
| `$XDG_DATA_HOME/overglot/models` | Verified OCR models |
| `$XDG_RUNTIME_DIR/overglot/control.sock` | Single-instance control socket |

Build and install into the user prefix:

```sh
# Generate the embedded English lexicon (no-op when it already matches the
# pinned checksum). Without it the build succeeds but the English gibberish
# filter fails open; release packaging should require it.
./scripts/fetch-lexicon.sh
OVERGLOT_REQUIRE_LEXICON=1 cargo build --release
packaging/install.sh
```

`PREFIX`, `BINDIR`, and `DATADIR` can be overridden. `BINARY` selects a
different built binary.

### Embedded English lexicon

The OCR crate embeds a normalized English word list (about 345 KB) used by the
gibberish filter. The list is **not** stored in the repository:
`scripts/fetch-lexicon.sh` generates it from the upstream ESDB/SCOWL checkout
pinned in `crates/overglot-ocr/data/lexicon.toml` (requires `git`, `python3`
with its `sqlite3` module, `make`, and `sha256sum`), verifies the pinned
SHA-256, and installs `crates/overglot-ocr/data/en-35.txt`.

- Offline or vendored builds can place a pre-generated `en-35.txt` at that
  path instead of running the fetch script; `build.rs` verifies it against the
  manifest either way.
- A build without a valid list emits a `cargo:warning` and runs with the
  lexical filter disabled (fail-open).
- Release builds must set `OVERGLOT_REQUIRE_LEXICON=1`; a missing or invalid
  list then fails the build instead of shipping a disabled filter. The CI
  release workflow (`.github/workflows/release.yml`) runs the fetch step and
  sets the flag, caching the generated file by its manifest hash.

The SCOWL/ESDB copyright and license notice is in [`../NOTICE.md`](../NOTICE.md)
and must ship with any binary or list asset that embeds the word list.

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
