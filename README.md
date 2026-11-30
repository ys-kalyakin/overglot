# overglot

Real-time subtitle translation for games on KDE Plasma Wayland.

overglot captures a monitor through the XDG Desktop Portal, recognizes Japanese
or English subtitles locally with PP-OCRv6, translates the text through an
OpenAI-compatible API (DeepSeek `deepseek-flash` by default), and draws a
click-through dialogue panel above the game. Streamed replies can appear
provisionally before the final translation arrives. The
panel keeps a fixed width and placement anchor, lets the newest translation
wrap fully and grow the panel within the output space, reserves slots for lines
that are still being translated, and retains previous lines instead of dropping
late results.

**Status:** code-complete for the MVP; live end-to-end validation is pending.
Capture, OCR, translation, overlay, the pipeline, settings, and the tray are
implemented. OCR output is filtered for duplicate detections and implausible
text, and a line that disappears before the settle time is not translated.
Live end-to-end verification on the KDE target machine is the remaining
validation step; see `docs/usage.md` for the checklist and current limitations.
Adjacent identical lines inside a single multi-line translation render once;
different source lines keep their own rows even when their translations match.
Diagnostics expose `transient_lines_dropped`, `duplicate_lines_suppressed`,
`short_text_ignored`, and `truncated_variants_suppressed` for tuning.

## Target environment

- KDE Plasma **6.7+** on a Wayland session (validated on Plasma 6.8.3, KWin
  6.8.3, Fedora 45).
- XDG Desktop Portal with ScreenCast (KDE backend).
- PipeWire 1.x and GStreamer 1.24+ with `pipewiresrc`, `videorate`,
  `videoconvert`, and `fdsink`; `gst-launch-1.0` must be on `PATH`.
- Noto Sans CJK JP (or another Japanese font) and a Cyrillic-capable UI font.
- Working OpenGL/EGL drivers for the settings window.
- A provider API key for translation, or a local OpenAI-compatible server that
  needs no key. OCR and capture work offline.

GNOME, wlroots compositors, X11, HDR, Gamescope/Steam Deck, and multiple
translation regions are **not** supported by this change.

## Install from a release

Download `overglot-<version>-x86_64-unknown-linux-gnu.tar.gz` and `SHA256SUMS`
from [Releases](https://github.com/ys-kalyakin/overglot/releases), verify the
archive, and extract it into a prefix (normally `~/.local`):

```sh
sha256sum --check SHA256SUMS
tar -C ~/.local -xf overglot-<version>-x86_64-unknown-linux-gnu.tar.gz
```

The archive contains `bin/` and `share/`: the binary, desktop entry, icon,
README, third-party notices, and license files. Make sure `~/.local/bin` is on
`PATH`, then run `overglot`.

## Build prerequisites

- Linux x86_64 (the only validated platform).
- Rust **1.91+** and Cargo. The workspace uses edition 2024.
- `clang`, `mold`, `pkg-config`, and Wayland/X11/EGL development headers.
  `.cargo/config.toml` links with clang and mold; install them or remove that
  config locally.
- No GStreamer development headers are needed at build time: capture runs
  `gst-launch-1.0` as a child process. The overlay and settings UI use the
  standard Wayland/OpenGL runtime libraries.
- Package names for the runtime pieces are listed in `docs/capture.md`.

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

## Build and test

Every command below is run from the repository root and was verified in a
clean shell on the reference machine.

```sh
# Fetch the English dictionary archive for the gibberish filter tests
# (idempotent; the app itself downloads it on first start).
./scripts/fetch-lexicon.sh

# Check the whole workspace.
cargo check --workspace --locked

# Build the application.
cargo build --workspace --locked

# Run the test suite.
cargo test --workspace --locked

# Run the pipeline (first launch opens the settings checklist).
cargo run -p overglot-app

# Open the settings window directly.
cargo run -p overglot-app -- settings

# Ask a running instance to start capture.
cargo run -p overglot-app -- capture

# Choose the subtitle region directly on the game screen.
cargo run -p overglot-app -- pick-region

# Show or close the translation-history reader in a running instance.
cargo run -p overglot-app -- history

# List game profiles and mark the active one.
cargo run -p overglot-app -- profiles

# Select a profile in a running instance.
cargo run -p overglot-app -- profile "Elden Ring"

# Activate a profile and launch a game (installed binary, e.g. in Steam).
overglot launch --profile "Elden Ring" -- %command%

# Validate the OCR fixture set.
python3 tests/fixtures/ocr/validate.py
```

The first run has no configuration or models. The settings checklist guides you
through granting capture, choosing the subtitle region, confirming the language
pair, choosing a translation provider and entering a key when required, and
downloading the OCR models. Until all items are complete the pipeline stays
idle. A credential-free local endpoint completes the provider step without a
key.

### English dictionary on first start

The English gibberish filter consults the official upstream Hunspell `en_US`
dictionary (187 KB archive), which is **not** committed to the repository and
no longer embedded in the binary. On first start the application downloads
the archive from the URL pinned in `crates/overglot-ocr/data/lexicon.toml`
(the release asset of the same upstream ESDB repository the dictionary comes
from), verifies the pinned byte size and SHA-256, unpacks the `.aff`/`.dic`
pair, and installs it atomically under `$XDG_DATA_HOME/overglot/lexicon/`
(the same directory scheme as the OCR models). A matching installed
dictionary is never re-downloaded.

- While the dictionary is absent — first start offline, a failed download,
  or a checksum mismatch — the filter fails open (no English block is
  lexically rejected) with a logged warning, and the installation is
  retried on the next start.
- The word oracle is the pure-Rust `spellbook` checker over the Hunspell
  dictionary, so the effective vocabulary is the full set of Hunspell
  wordforms (the raw `en_US.dic` holds 47,551 entries).
- `scripts/fetch-lexicon.sh` downloads and verifies the same pinned archive
  for tests and CI (requires `curl` or `wget`, and `sha256sum`); re-running
  it is a no-op when the archive matches the manifest.

Provenance and the checksum are documented in
`crates/overglot-ocr/data/README.md`; the filtering behavior in `docs/ocr.md`.

## License

Overglot is licensed under `MIT OR Apache-2.0`; see
[LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE). The English
Hunspell dictionary is downloaded at runtime, not embedded. Its ESDB/SCOWL
copyright and license notice is in [NOTICE.md](NOTICE.md) and accompanies any
distributed copy of the dictionary.

## Configuration

The application will read
`$XDG_CONFIG_HOME/overglot/config.toml` (normally
`~/.local/share` is for models and `~/.config/overglot` for config). The schema
is versioned, validated, and written atomically with owner-only permissions.

```toml
version = 2
active_profile = "default"

[ui]
language = "system"        # system | ru | en; system follows LC_ALL,
                           # LC_MESSAGES, then LANG, falling back to Russian

# general, region, dialogue.advance_mode, and dialogue.text_reveal are
# defaults for new profiles. setup is retained for the default-profile
# migration. The active profile's values live in profiles/<slug>.toml and
# override them.
[general]
source_language = "auto"   # auto | ja | en
target_language = "ru"
game_notes = ""
translation_style = "neutral" # neutral | gangster | fantasy | sci-fi | ...

[capture]
backend = "auto"           # auto | portal
fps = 4                    # 1..=10
# output = "DP-1"          # game monitor connector, empty = primary/auto
# restore_token = "..."     # written after the first successful grant;
#                            # cleared when the selected monitor changes

[region]
x = 0.15
y = 0.78
w = 0.70
h = 0.16
# Optional edge-attached cutouts excluded from OCR, in monitor fractions.
# Shift+drag in the fullscreen picker adds them; a new base drag clears them.
# [[region.cutouts]]
# x = 0.15
# y = 0.78
# w = 0.10
# h = 0.08

[setup]
region_confirmed = false
languages_confirmed = false

[ocr]
engine = "ppocr-v6"
confidence = 0.5
min_chars = 2
threads = 2

[pipeline]
settle_ms = 500            # 0 confirms on the next tick
growth_settle_ms = 1000    # wait after a growing line; 0 disables
similarity = 0.85
linger_ms = 2500
min_text_chars = 15        # ignore shorter OCR fragments; 0 disables

[dialogue]
advance_mode = "auto"      # auto | manual
text_reveal = "typewriter" # typewriter | instant
min_visible_ms = 1000      # auto mode only
max_pending_lines = 12

[overlay]
backend = "auto"           # auto | layer-shell
mode = "panel"             # panel | in_place
placement = "below"        # below | above | overlay | manual
gap_px = 24
# manual_x = 320           # maximum-footprint top-left in logical output pixels
# manual_y = 640
font_size = 28
# font_family = "Noto Sans" # installed family; omit for the system default
max_width_px = 900
history_slots = 2          # previous lines above the current one; 0..=4
slot_lines = 2             # previous-entry text lines; current wraps fully; 1..=4
previous_alpha = 0.5       # previous-line dimming; 0..=1
placeholder = "source"     # source | dots | none
padding = 12
corner_radius = 8
text_color = "#FFFFFFFF"
background = "#000000B0"

[translation]
max_in_flight = 3          # concurrent requests; 1..=5

[translation.openai]
preset = "deepseek"        # deepseek | generic
base_url = "https://api.deepseek.com"
model = "deepseek-flash"
context_lines = 3
min_context_chars = 20
timeout_ms = 5000
stream = true
api_key_required = true
# extra_body = '{"top_p":0.9}'
# api_key = "..."          # prefer OVERGLOT_TRANSLATION_API_KEY
```

For a local server, use `preset = "generic"`, the server's `base_url` (for
example `http://127.0.0.1:8015/v1`), its model name, and
`api_key_required = false`. An existing `[translation.deepseek]` section is read
and migrated to `[translation.openai]` on save.

Missing sections use the documented defaults. Invalid values are reported in
warnings and replaced by defaults; a malformed file is preserved for inspection
and the application still starts. The old `overlay.max_lines` field is ignored
with a deprecation warning; `overlay.slot_lines` replaces it.

`overlay.mode` selects `panel` for the normal subtitle panel or `in_place` for
opaque translated blocks drawn over the recognized text positions. In-place mode
has no panel history, pending placeholders, or placement controls; it requires
KWin capture exclusion because the blocks cover the OCR region. The mode is stored
per profile and is independent of the optional position override, so clearing a
profile's position does not switch it back to panel mode. In **Settings → Overlay**
the per-profile selector offers **Panel** and **In place**; the in-place preview
shows opaque mock cards and hides placement, history, pending, and pacing controls.

`overlay.placement` selects `below` or `above` for an adjacent panel, `overlay`
for a panel centered on the captured subtitles (it may cover them), or `manual`
for the maximum-footprint top-left in `manual_x`/`manual_y`. A manual panel
keeps its bottom edge fixed at that footprint's bottom and grows upward, so the
newest line stays where the positioning session placed it. Positioning belongs
to the active game profile; the global `[overlay]` values are defaults for new
profiles. A profile can override the whole block:

```toml
# profiles/elden-ring.toml
[overlay]
mode = "in_place"
placement = "manual"
gap_px = 24
manual_x = 320
manual_y = 640
```

When an overlapping panel is active, Overglot asks KWin to exclude the overlay
surface from ScreenCast before drawing it. KWin scripting and
`Window.excludeFromCapture` are required; without them, `overlay` and
overlapping `manual` positions are refused and the app keeps `below`/`above`
working. The exclusion is active only while the panel can cover the subtitle
region, so adjacent panels remain visible to other recordings.

### Translation history

Overglot keeps the last 200 dialogue lines that entered the overlay in memory,
with the recognized source text, the finished translation, and a marker for a
failed translation. Open the fullscreen reader from the tray (**История
перевода…**) or with `overglot history`; run the command again to close it. To
open it with one key, bind `overglot history` to a shortcut in KDE System
Settings → Shortcuts → Custom.

The reader dims the game and draws a paged list on the game monitor. The
translation is primary text, the source is smaller and dimmed, and failed
entries keep the source with a warning marker. Up/Down move one entry,
PgUp/PgDn move one page, Home/End jump to the ends, the pointer wheel scrolls,
and Esc, Enter, or a right-click closes it. It opens on the newest entry.

While the reader is open, OCR frame forwarding is paused and the passive
overlay is hidden, like the region picker and positioning session. Translations
already in flight still finish and update the list. Closing the reader restores
the latest overlay panel and input to the game. History survives pause and
settings changes; it is cleared when the active game profile changes and when
Overglot exits. It is never written to disk or to logs.

### Interface language

The settings window and tray use Russian or English. Select the language on
the settings Overview page:

- **System** (default) follows `LC_ALL`, then `LC_MESSAGES`, then `LANG`, and
  falls back to Russian when the locale is unset, unsupported, or `C`/`POSIX`.
  The config keeps `system`, so a later desktop-locale change applies on the
  next start.
- **Russian** and **English** select a complete catalog explicitly.

The setting is global and lives in `[ui].language` in the global config, not in
a game profile. It changes only interface text, not the translation source,
target language, style, or cache. A change applies to the open settings window
immediately and reaches the running tray without a restart. This applies to
the settings pages, tray menu and tooltip, setup checklist, progress messages,
status labels, and user-facing errors. Logs and raw diagnostic details remain
technical. To roll back to an older build, stop Overglot, remove the `[ui]`
table, and restart.

### Game profiles

A profile is a named, game-specific override stored in
`$XDG_CONFIG_HOME/overglot/profiles/<slug>.toml` with mode `0600` (the
directory is `0700`). It owns the subtitle region, source language, target
language, game information, dialogue advance mode, translation style, overlay display
mode, overlay placement mode and gap, optional manual overlay coordinates, and the
region/language setup confirmations. Provider, credentials, OCR models and tuning, capture
backend and output, pipeline timing, and overlay appearance remain global.

`translation_style` selects a built-in genre voice for the translation prompt.
The default is `neutral`; the other ids are `gangster`, `fantasy`, `sci-fi`,
`horror`, `military`, `historical`, `anime`, `comedy`, `noir`, `western`,
`post-apocalyptic`, `superhero`, and `steampunk`. The style changes tone only,
is stored per profile, and an older profile without the key loads as `neutral`.

The active profile is stored in `active_profile` in `config.toml`. Existing
version-1 configurations are migrated into a `default` profile and a
`config.toml.v1.bak` backup is kept. Profiles are selected from the settings
window, the tray, the `overglot profile` command, or a launcher wrapper:

```sh
# Steam launch options
overglot launch --profile "Elden Ring" -- %command%
```

The wrapper activates the profile, starts Overglot in a detached process if it
is not running, ensures capture is resumed, and then executes the game. An
unknown profile fails before the game starts. A game on another monitor still
needs a new portal grant: the portal chooses the captured monitor, and profiles
do not change that source. Selecting a different **Игровой монитор** stops the
old stream and clears the grant; press **Запросить захват** to choose the new
monitor in the system dialog. A stored grant that restores nothing within its
deadline is cleared automatically, and a stream reported from the wrong monitor
is rejected before OCR runs. A new request replaces an abandoned start, and a
session that produces no first frame or stops delivering frames is cleared by
the liveness watchdog, so recovery needs one action instead of an application
restart.

`advance_mode` is an explicit, per-profile choice. Use `manual` when the game
waits for the player and `auto` when dialogue advances on its own. The mode is
never inferred from subtitle timing. In auto mode a ready translation stays
visible for `min_visible_ms` before the history scrolls, and lines that arrive
faster than translation wait in a bounded queue.

`text_reveal` is also an explicit, per-profile choice. Use `instant` when the
game shows the complete line at once; it disables that profile's settle and
growth waits. Use `typewriter` when the line is typed out or revealed in
pieces; it uses the global `pipeline.settle_ms` and
`pipeline.growth_settle_ms`.

`pipeline.min_text_chars` (default 15) drops recognized source text shorter than
the configured character count before it can create a line, request a
translation, or reserve an overlay slot. Set it to 0 to disable the filter; a
high value filters OCR noise but may also hide legitimate short interjections.

### Credentials

The provider key is resolved from `OVERGLOT_TRANSLATION_API_KEY` first, then
the legacy `DEEPSEEK_API_KEY`, then `[translation.openai].api_key`. The key is
never logged or included in diagnostics: the config stores it as a redacted
type, and the logging writer replaces registered secrets in every output line.
A credential-free endpoint is allowed when `api_key_required = false`.

### Translation cache

Completed translations persist across restarts so a repeated line with the same
exact context is served without a provider request. The cache is a single-file
embedded key-value store (redb) at `$XDG_CACHE_HOME/overglot/translations.redb`,
falling back to `~/.cache/overglot/translations.redb`; the directory is mode
`0700` and the file mode `0600`. The hot layer keeps 1,024 entries, and the
store is bounded to 20,000 entries with least-recently-used pruning.

Context components are part of the cache key. Changing the provider endpoint,
model, target language, game notes, or context settings makes earlier entries
unreachable for the new context, but it does not clear the store; switching
game profiles also preserves the cache, so returning to a profile can reuse its
translations. An existing `translations.jsonl` file from a previous version is
imported once on first start of the new store and removed afterwards. To
reset the cache manually, stop the application and delete the store file; the
next run starts empty and recreates it. Deleting it is safe and is the rollback
path for the persistent cache.

### Models

PP-OCRv6 small (detection + recognition) is expected at:

```text
$XDG_DATA_HOME/overglot/models/ppocrv6/small_det/inference.onnx
$XDG_DATA_HOME/overglot/models/ppocrv6/small_det/inference.yml
$XDG_DATA_HOME/overglot/models/ppocrv6/small_rec/inference.onnx
$XDG_DATA_HOME/overglot/models/ppocrv6/small_rec/inference.yml
```

The settings window downloads and checksum-verifies them on first use. The
spike reports and benchmark data are in `docs/spikes/`.

## Privacy

Captured frames are processed locally. Only recognized subtitle text (plus
configured game notes and up to three completed previous lines) is sent to the
configured translation provider. With a local OpenAI-compatible endpoint the
text does not leave the machine. Up to `translation.max_in_flight` lines may be
translated at once. No image data leaves the machine. Recognized subtitle text
and its translations are also stored locally in the owner-only translation
cache described above; delete the store file to remove them. The translation-history
reader keeps the latest 200 displayed lines in memory only: the records are
never written to disk or logs and are cleared on exit or when the game profile
changes.

## Documentation

- `docs/usage.md` — user guide, first-run flow, and troubleshooting.
- `docs/settings.md` — settings, tray, and single-instance control.
- `docs/region-picker.md` — on-screen subtitle-region selection and controls.
- `docs/capture.md` — portal permissions, scaling, CPU budget, and reconnect.
- `docs/spikes/environment.md` — target machine and protocol capabilities.
- `docs/spikes/layer-shell.md` — overlay-above-fullscreen and click-through spike.
- `docs/spikes/portal-capture.md` — portal session, stream geometry, restore tokens.
- `docs/spikes/ocr.md` — PP-OCRv6 accuracy and latency on the fixture set.
- `docs/performance.md` — measured OCR, capture, and end-to-end numbers.
- `packaging/README.md` — install layout and runtime dependencies.
- `tests/fixtures/ocr/` — real Japanese/English game frames and blank frame.
