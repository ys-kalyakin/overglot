# overglot

Real-time subtitle translation for games on KDE Plasma Wayland.

overglot captures a monitor through the XDG Desktop Portal, recognizes Japanese
or English subtitles locally with PP-OCRv6, translates the text through an
OpenAI-compatible API (DeepSeek `deepseek-flash` by default), and draws a
click-through dialogue panel above the game. Streamed replies can appear
provisionally before the final translation arrives. The
panel keeps a fixed size and position, reserves slots for lines that are still
being translated, and retains previous lines instead of dropping late results.

**Status:** feature-complete for the MVP. Capture, OCR, translation, overlay,
the pipeline, settings, and the tray are implemented. OCR output is filtered for
duplicate detections and implausible text, and a line that disappears before the
settle time is not translated. Live end-to-end verification on the KDE target
machine is the remaining validation step; see `docs/usage.md` for the checklist
and current limitations. Diagnostics expose `transient_lines_dropped`,
`duplicate_lines_suppressed`, `short_text_ignored`, and
`truncated_variants_suppressed` for tuning.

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

## Build prerequisites

- Linux x86_64 (the only validated platform).
- Rust **1.91+** and Cargo. The workspace uses edition 2024.
- No GStreamer development headers are needed at build time: capture runs
  `gst-launch-1.0` as a child process. The overlay and settings UI use the
  standard Wayland/OpenGL runtime libraries.
- Package names for the runtime pieces are listed in `docs/capture.md`.

## Build and test

Every command below is run from the repository root and was verified in a
clean shell on the reference machine.

```sh
# Check the whole workspace.
cargo check --workspace

# Build the application.
cargo build --workspace

# Run the test suite.
cargo test --workspace

# Run the pipeline (first launch opens the settings checklist).
cargo run -p overglot-app

# Open the settings window directly.
cargo run -p overglot-app -- settings

# Ask a running instance to start capture.
cargo run -p overglot-app -- capture

# Choose the subtitle region directly on the game screen.
cargo run -p overglot-app -- pick-region

# Validate the OCR fixture set.
python3 tests/fixtures/ocr/validate.py
```

The first run has no configuration or models. The settings checklist guides you
through granting capture, choosing the subtitle region, confirming the language
pair, choosing a translation provider and entering a key when required, and
downloading the OCR models. Until all items are complete the pipeline stays
idle. A credential-free local endpoint completes the provider step without a
key.

## Configuration

The application will read
`$XDG_CONFIG_HOME/overglot/config.toml` (normally
`~/.local/share` is for models and `~/.config/overglot` for config). The schema
is versioned, validated, and written atomically with owner-only permissions.

```toml
version = 1

[general]
source_language = "auto"   # auto | ja | en
target_language = "ru"
game_notes = ""

[capture]
backend = "auto"           # auto | portal
fps = 4                    # 1..=10
# output = "DP-1"          # game monitor connector, empty = primary
# restore_token = "..."     # written after the first successful grant

[region]
x = 0.15
y = 0.78
w = 0.70
h = 0.16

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
min_visible_ms = 1000      # auto mode only
max_pending_lines = 12

[overlay]
backend = "auto"           # auto | layer-shell
placement = "below"        # below | above
gap_px = 24
font_size = 28
# font_family = "Noto Sans" # installed family; omit for the system default
max_width_px = 900
history_slots = 2          # previous lines above the current one; 0..=4
slot_lines = 2             # text lines per slot; 1..=4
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

`advance_mode` is an explicit choice. Use `manual` when the game waits for the
player and `auto` when dialogue advances on its own. The mode is never inferred
from subtitle timing. In auto mode a ready translation stays visible for
`min_visible_ms` before the history scrolls, and lines that arrive faster than
translation wait in a bounded queue.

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
exact context is served without a provider request. The cache is an append-only
journal at `$XDG_CACHE_HOME/overglot/translations.jsonl`, falling back to
`~/.cache/overglot/translations.jsonl`; the directory is mode `0700` and the
file mode `0600`. The hot layer keeps 1,024 entries, and the journal is bounded
to 20,000 entries and 32 MiB with least-recently-used pruning and automatic
compaction.

Only changes to the provider endpoint, model, target language, game notes, or
context settings clear the cache. To reset it manually, stop the application and delete
the journal; the next run starts empty and recreates the file. Deleting it is
safe and is the rollback path for the persistent cache.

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
cache described above; delete the journal to remove them.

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
