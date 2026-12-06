# Configuration

Overglot stores configuration as TOML. Most users should change it through the
[settings window](settings.md); this page is the complete reference for defaults,
ranges, file locations, and migrations.

## Files and migration

| Path | Contents | Permissions |
|---|---|---|
| `$XDG_CONFIG_HOME/overglot/config.toml` | Global configuration and the active profile slug | `0600`, directory `0700` |
| `$XDG_CONFIG_HOME/overglot/profiles/<slug>.toml` | Per-game profiles | `0600`, directory `0700` |
| `$XDG_DATA_HOME/overglot/models/ppocrv6/` | Verified OCR models | — |
| `$XDG_DATA_HOME/overglot/lexicon/` | English Hunspell dictionary | — |
| `$XDG_DATA_HOME/overglot/bergamot/` | Offline engine and language packages | — |
| `$XDG_CACHE_HOME/overglot/translations.redb` | Translation cache | `0600`, directory `0700` |
| `$XDG_RUNTIME_DIR/overglot/control.sock` | Single-instance control socket | `0600`, directory `0700` |

When the XDG variables are unset, the usual defaults apply: `~/.config`,
`~/.local/share`, `~/.cache`, and the session runtime directory. If
`$XDG_RUNTIME_DIR` is missing, the control socket falls back to a per-uid
directory in the system temporary directory.

The file is read at startup. If a section is missing, its defaults are used. An
invalid value is reported as a warning and replaced by its default; the rest of
the file is still applied. A file that cannot be parsed as TOML is preserved
untouched, and Overglot starts with defaults instead of overwriting it.

### Version 1 migration

A version 1 file is migrated once:

- its settings become the **default** profile;
- the new global file is written with `version = 2`;
- the original file is kept next to it as `config.toml.v1.bak`;
- the old `[translation.deepseek]` table is read as `[translation.openai]` and
  rewritten under the new name on the next save;
- the legacy `overlay.max_lines` key is ignored with a deprecation warning;
  use `history_slots` and `slot_lines` instead.

## Complete example

This is the default effective configuration. Optional keys are shown commented
out. Profiles contain the profile-owned subset of these sections; the global
file keeps the rest.

```toml
version = 2
active_profile = "default"

[ui]
# system, ru, or en
language = "system"

[general]
# auto, ja, or en
source_language = "auto"
target_language = "ru"
game_notes = ""
translation_style = "neutral"  # neutral, gangster, fantasy, sci-fi, ...

[capture]
backend = "auto"               # auto or portal
fps = 4                        # 1..=10
# output = "DP-1"              # connector name
# restore_token = "..."        # managed by the portal flow

[region]
x = 0.15
y = 0.78
w = 0.70
h = 0.16

# [[region.cutouts]]
# x = 0.15
# y = 0.78
# w = 0.10
# h = 0.05

[setup]
region_confirmed = false
languages_confirmed = false

[ocr]
engine = "ppocr-v6"
confidence = 0.5               # 0..=1
min_chars = 2                  # 1..=100
threads = 2                    # 1..=16
det_limit_side_len = 960       # 480..=1280
enhance_contrast = false       # profile-owned; grayscale contrast before OCR

[pipeline]
settle_ms = 500                # 0..=10000
growth_settle_ms = 1000        # 0..=10000
similarity = 0.85              # 0..=1
linger_ms = 2500               # 0..=60000
min_text_chars = 15            # 0..=100
filter_patterns = []           # up to 64 regexes, 512 chars each

# adaptive OCR focus band
idle_enter_threshold = 0.01
idle_unlock_threshold = 0.02
idle_text_similarity = 0.95
idle_passes = 3                # 1..=10
idle_min_ms = 250
idle_sample_ms = 1500          # 200..=10000, OCR probe interval
idle_deep_sample_ms = 6000     # 500..=30000, >= idle_sample_ms
idle_burst_samples = 8         # 1..=64

[dialogue]
advance_mode = "auto"          # auto or manual
text_reveal = "typewriter"     # typewriter or instant
static_content_idle = true     # false = high CPU
min_visible_ms = 1000          # 0..=10000
max_pending_lines = 12         # 1..=64

[overlay]
backend = "auto"               # auto or layer-shell
mode = "panel"                 # panel or in_place
in_place_grouping = "background"  # background or nearby
placement = "below"            # below, above, overlay, or manual
gap_px = 24                    # 0..=1000
# manual_x = 100               # 0..=100000, requires manual_y
# manual_y = 100
font_size = 28                 # 6..=200
# font_family = "Noto Sans"
max_width_px = 900             # 100..=10000
history_slots = 2              # 0..=4
slot_lines = 2                 # 1..=4
previous_alpha = 0.5           # 0..=1
placeholder = "source"         # source, dots, or none
padding = 12                   # 0..=100
corner_radius = 8              # 0..=100
text_color = "#FFFFFFFF"
background = "#000000B0"

[translation]
max_in_flight = 3              # 1..=5
# Ordered fallback chain. The first entry is primary.
engines = ["openai"]           # openai, gigachat, ollama, deepl, google, bergamot

[translation.openai]
preset = "deepseek"            # deepseek or generic
base_url = "https://api.deepseek.com"
model = "deepseek-flash"
context_lines = 3              # 0..=10
min_context_chars = 20         # 0..=1000
timeout_ms = 5000              # 500..=60000, shared by the whole chain
stream = true
api_key_required = true
# extra_body = '{"thinking": {"type": "disabled"}}'
# api_key = "sk-..."           # prefer the environment variable

[translation.gigachat]
model = "GigaChat-2-Max"
# auth_key = "..."             # prefer GIGACHAT_AUTH_KEY

[translation.ollama]
host = "http://127.0.0.1:11434"
model = ""                     # required when Ollama is enabled
stream = true

[translation.deepl]
# api_key = "..."              # keys ending in :fx use the free host

[translation.google]

[translation.bergamot]
```

## `[ui]`

| Key | Default | Values |
|---|---|---|
| `language` | `system` | `system`, `ru`, `en` |

`system` follows `LC_ALL`, `LC_MESSAGES`, and `LANG`; an unsupported locale falls
back to Russian. This section is global and is never stored per profile.

## `[general]`

| Key | Default | Values |
|---|---|---|
| `source_language` | `auto` | `auto`, `ja`, `en` |
| `target_language` | `ru` | language code |
| `game_notes` | empty | free text |
| `translation_style` | `neutral` | see below |

Styles: `neutral`, `gangster`, `fantasy`, `sci-fi`, `horror`, `military`,
`historical`, `anime`, `comedy`, `noir`, `western`, `post-apocalyptic`,
`superhero`, `steampunk`.

These keys are profile-owned. `auto` infers Japanese from kana or CJK glyphs and
uses English otherwise.

## `[capture]`

| Key | Default | Values |
|---|---|---|
| `backend` | `auto` | `auto`, `portal` |
| `fps` | `4` | `1..=10` |
| `output` | unset | monitor connector, e.g. `DP-1` |
| `restore_token` | unset | managed by the portal |

`output` pins the monitor that the picker targets and disambiguates same-sized
outputs during calibration. `restore_token` is a secret written after a
successful grant; do not edit it by hand. This section is global.

## `[region]`

| Key | Default | Meaning |
|---|---|---|
| `x`, `y`, `w`, `h` | `0.15`, `0.78`, `0.70`, `0.16` | Normalized fractions of the output, `0..=1` |
| `[[region.cutouts]]` | none | Edge-attached rectangles excluded from OCR |

Each cutout uses the same `x`, `y`, `w`, `h` keys and must lie inside the base,
touch an edge, and leave part of the base unmasked. The region is profile-owned.
See [Region picker](region-picker.md).

## `[setup]`

| Key | Default | Meaning |
|---|---|---|
| `region_confirmed` | `false` | The user reviewed the region for this profile |
| `languages_confirmed` | `false` | The user reviewed the language pair |

Both are profile-owned. Setting them by hand bypasses the setup checklist for
that profile.

## `[ocr]`

| Key | Default | Range |
|---|---|---|
| `engine` | `ppocr-v6` | fixed |
| `confidence` | `0.5` | `0..=1` |
| `min_chars` | `2` | `1..=100` |
| `threads` | `2` | `1..=16` |
| `det_limit_side_len` | `960` | `480..=1280`; lower values cut CPU but may lose small text |
| `enhance_contrast` | `false` | boolean; profile-owned grayscale contrast normalization |

`enhance_contrast` is profile-owned; the global value is the default for new
profiles. When enabled, Overglot converts the OCR input to grayscale and
stretches its contrast before detection. It helps light text on busy backgrounds
but can add false detections; leave it off for games that already recognize
well. The original captured frame still drives change detection and overlay
placement.

Use 4 threads when the game leaves CPU headroom; the total CPU cost is similar,
but Japanese wall time drops by roughly 20%. See [OCR](ocr.md).

## `[pipeline]`

| Key | Default | Range | Meaning |
|---|---|---|---|
| `settle_ms` | `500` | `0..=10000` | Wait for a new line to stabilize |
| `growth_settle_ms` | `1000` | `0..=10000` | Extra wait when a line grows |
| `similarity` | `0.85` | `0..=1` | Frame-similarity threshold |
| `linger_ms` | `2500` | `0..=60000` | How long a previous line stays |
| `min_text_chars` | `15` | `0..=100` | Minimum panel source length; 0 disables; in-place mode ignores it |
| `filter_patterns` | `[]` | up to 64 × 512 chars | Custom OCR regexes |

Static-content idle ladder (adaptive OCR):

| Key | Default | Range | Meaning |
|---|---|---|---|
| `idle_enter_threshold` | `0.01` | `0..=1` | Quiet threshold for the subtitle band |
| `idle_unlock_threshold` | `0.02` | `0..=1` | Band change needed to leave idle; must exceed enter |
| `idle_text_similarity` | `0.95` | `0..=1` | OCR text similarity to enter idle |
| `idle_passes` | `3` | `1..=10` | Consecutive similar passes before idle |
| `idle_min_ms` | `250` | duration | Minimum idle time before a quiet band unlocks |
| `idle_sample_ms` | `1500` | `200..=10000` | OCR probe interval in idle; capture fps is unchanged |
| `idle_deep_sample_ms` | `6000` | `500..=30000` | OCR probe interval in deep idle; at least `idle_sample_ms` |
| `idle_burst_samples` | `8` | `1..=64` | Fast probes after idle ends |

`filter_patterns` is profile-owned; the global list is the default for new
profiles. Patterns are regular expressions applied to OCR lines and in-place
blocks before translation. Matching fragments are removed, and a block emptied
by a filter is not translated. Use `(?i)` for case-insensitive matching. Invalid
regexes are reported and ignored.

## `[dialogue]`

| Key | Default | Range |
|---|---|---|
| `advance_mode` | `auto` | `auto`, `manual` |
| `text_reveal` | `typewriter` | `typewriter`, `instant` |
| `static_content_idle` | `true` | boolean; `false` disables adaptive OCR and is the high-CPU choice |
| `min_visible_ms` | `1000` | `0..=10000` |
| `max_pending_lines` | `12` | `1..=64` |

These keys are profile-owned. `instant` disables the settle waits for that
profile; `typewriter` uses the global pipeline timings.

## `[overlay]`

| Key | Default | Range / values |
|---|---|---|
| `backend` | `auto` | `auto`, `layer-shell` |
| `mode` | `panel` | `panel`, `in_place` |
| `in_place_grouping` | `background` | `nearby`, `background` |
| `placement` | `below` | `below`, `above`, `overlay`, `manual` |
| `gap_px` | `24` | `0..=1000` |
| `manual_x`, `manual_y` | unset | `0..=100000`; both required for `manual` |
| `font_size` | `28` | `6..=200` |
| `font_family` | unset | installed family; empty means system sans-serif |
| `text_align` | `left` | `left`, `center`, `right` |
| `max_width_px` | `900` | `100..=10000` |
| `history_slots` | `2` | `0..=4` |
| `slot_lines` | `2` | `1..=4` |
| `previous_alpha` | `0.5` | `0..=1` |
| `placeholder` | `source` | `source`, `dots`, `none` |
| `padding` | `12` | `0..=100` |
| `corner_radius` | `8` | `0..=100` |
| `text_color` | `#FFFFFFFF` | `#RRGGBBAA` |
| `background` | `#000000B0` | `#RRGGBBAA` |

`mode`, `in_place_grouping`, `placement`, `gap_px`, and the manual coordinates
are profile-owned. Appearance keys are global. A `manual` placement without both
coordinates is invalid and falls back to `below` with a warning.

In-place grouping selects how stacked OCR lines share a card. `nearby` keeps the
geometric merge: any vertically adjacent lines with horizontal overlap become one
block, even a name or answer choices. `background` also requires the gap to look
like the plate behind both lines, so separate bubbles and a name tab stay separate.
An unknown value warns and falls back to `background`; a profile without the key
follows the global value.

## `[translation]`

| Key | Default | Range |
|---|---|---|
| `max_in_flight` | `3` | `1..=5` |
| `engines` | `["openai"]` | ordered, unique engine names |

Engine names: `openai`, `gigachat`, `ollama`, `deepl`, `google`, `bergamot`.
The first entry is the primary engine; all engines are tried in order for one
line and share the overall timeout. Unknown or duplicate names are dropped. An
empty list falls back to `["openai"]`; at least one engine is required.

### `[translation.openai]`

| Key | Default | Range / values |
|---|---|---|
| `preset` | `deepseek` | `deepseek`, `generic` |
| `base_url` | `https://api.deepseek.com` | endpoint URL |
| `model` | `deepseek-flash` | model name |
| `context_lines` | `3` | `0..=10` |
| `min_context_chars` | `20` | `0..=1000` |
| `timeout_ms` | `5000` | `500..=60000` |
| `stream` | `true` | boolean |
| `api_key_required` | `true` | boolean |
| `extra_body` | unset | JSON object encoded as a TOML string |
| `api_key` | unset | secret |

The `deepseek` preset keeps the historical cache identity for
`https://api.deepseek.com`. The `generic` preset adapts to any OpenAI-compatible
chat endpoint.

### `[translation.gigachat]`

| Key | Default | Range / values |
|---|---|---|
| `model` | `GigaChat-2-Max` | GigaChat model name |
| `auth_key` | unset | secret authorization key |

The endpoint is fixed at `https://api.giga.chat/v1`. The key is exchanged for a
short-lived OAuth token in memory. `GIGACHAT_AUTH_KEY` and
`GIGACHAT_CREDENTIALS` override the stored key.

### `[translation.ollama]`

| Key | Default | Meaning |
|---|---|---|
| `host` | `http://127.0.0.1:11434` | Ollama server |
| `model` | empty | required when Ollama is enabled |
| `stream` | `true` | stream `/api/chat` replies |

### `[translation.deepl]`

| Key | Default | Meaning |
|---|---|---|
| `api_key` | unset | DeepL key; keys ending in `:fx` use the free host |

### `[translation.google]` and `[translation.bergamot]`

Both tables are reserved and have no keys. Google uses its credential-free web
endpoint. Bergamot engine files and language packages are managed as downloaded
packages, not configuration fields.

## Credentials

The API key is resolved in this order:

1. `OVERGLOT_TRANSLATION_API_KEY`;
2. `DEEPSEEK_API_KEY` (legacy fallback);
3. `translation.openai.api_key` in the configuration.

The environment wins. A blank environment value is ignored. The DeepL key is
stored only in `translation.deepl.api_key`. GigaChat uses `GIGACHAT_AUTH_KEY`,
then `GIGACHAT_CREDENTIALS`, then `translation.gigachat.auth_key`. Keys are
redacted from logs and masked in the settings window.

## Applying changes

The settings window saves after 500 ms. Editing the file by hand requires a
restart, except where the UI says a change applies live. Invalid values never
overwrite the last valid configuration from the settings window; a malformed
hand-edited file is left in place so you can repair it.
