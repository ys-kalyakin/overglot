# Troubleshooting

Run `overglot doctor` first. It prints one status line per environment, setup,
and backend check with a fix for failures, and it does not open a portal dialog
or change state. Include the failing check identifiers in a bug report.

Then check the **Overview** page: its status card and warnings name the failing
stage. The tray status and `RUST_LOG=debug` logs add detail.

## Setup and capture

### The portal dialog does not appear

- Confirm KDE Plasma 6.7+ and a Wayland session.
- Confirm `xdg-desktop-portal` and `xdg-desktop-portal-kde` are installed and
  running.
- Press **Request capture** again. A dismissed dialog leaves capture stopped by
  design.
- Run `overglot capture`; it prints the structured outcome instead of silently
  queueing a request.

### The dialog was dismissed or the token was rejected

Capture stays stopped until you ask again. A rejected token is cleared
automatically so the next request opens one fresh dialog. Do not retry in a loop.

### The wrong monitor is shared

Set **Game monitor** explicitly on the Capture page. The portal chooses the
stream; Overglot rejects a clear mismatch but cannot change the portal's choice.
Selecting a different explicit monitor stops the old stream and clears the grant,
so the next request asks for the new monitor.

### The stream starts and immediately ends

KWin may report `Stream error: target not found`. Check the monitor at the kernel
level:

```sh
cat /sys/class/drm/card1-DP-1/status
kscreen-doctor -o
journalctl --user --since '5 minutes ago' | grep -i 'DP-1\|hotplug'
```

A `disconnected` or flapping connector cannot be captured by any portal client.
Reseat the cable, try another port, or move the game to a stable monitor.

### Capture works but calibration fails

The portal stream size must match an output's logical size × scale within 2
pixels, or the mapping must name a known connector. Set the game monitor
explicitly. If two monitors have identical geometry, the configured one wins;
without a configured output, an ambiguous match is rejected. Keep the overlay
hidden until calibration succeeds.

### Frames per second changes do not apply

Changing FPS restarts the GStreamer child and briefly interrupts the stream. If
capture remains stopped, request it again. Check that `gst-launch-1.0`,
`pipewiresrc`, `videorate`, `videoconvert`, and `fdsink` are installed.

## Overlay

### The overlay is invisible

Check in this order:

1. The pipeline is not paused and setup is complete.
2. A capture grant exists and frames are arriving.
3. The game monitor and region are correct.
4. The panel has content; an empty panel is hidden rather than drawn as a box.
5. **Below** or **Above** fits next to the region. If neither side has room, the
   overlay stays hidden and reports a placement error.
6. **Overlay**, **Manual**, and **In place** require KWin capture exclusion. If
   the KWin bridge is unavailable, switch to Panel with Below or Above.
7. You are on KDE Plasma Wayland. GNOME, wlroots, and X11 are unsupported.

### In-place mode shows nothing

In-place cards require KWin capture exclusion. If the bridge fails, Overglot
shows no cards and reports an actionable error. Switch the profile to **Panel**
and use **Below** or **Above**. A dense menu grid is ignored by design; cards
return when dialogue does.

### The panel is on the wrong side or partly off-screen

Open **Position on screen…** and save a valid manual position, or choose another
placement. Manual coordinates are clamped after a resolution change, not scaled;
reset the profile's position if it no longer fits. The panel is allowed to
overlap other windows and desktop panels; only the OCR region is protected.

### Text looks soft or small

The overlay renders at the nearest integer buffer scale. At 150% or 175% it can
look slightly soft or small. Fractional-scale rendering is not implemented.
Changing the compositor scale to 100% or 200% avoids this.

### A font is missing

Choose an installed family or return to the system sans-serif default. Japanese
target text needs a CJK fallback such as Noto Sans CJK JP; Cyrillic needs a font
with Cyrillic glyphs. Overglot reports a fallback warning when the selected font
is unavailable.

## OCR

### OCR models are missing, partial, or corrupt

Open the Capture page and press **Download / repair**. It verifies existing files
and downloads only missing or corrupt ones. The models are about 31 MB. A failed
download leaves the old files untouched. If the disk is full or the data
directory is not writable, fix the path in [Configuration](configuration.md).

### OCR finds nothing

- Check the region: it must contain the subtitles, not a cutout or a menu.
- Raise the region slightly if the text sits above it.
- Lower **Confidence** only after checking the region.
- **Minimum characters** may be too high for short lines; the default is 2, while
  `pipeline.min_text_chars` default 15 also filters panel lines before
  translation. In-place mode ignores `min_text_chars`.
- If the English dictionary is absent, the lexical filter fails open; this should
  not block valid text.

### OCR returns garbage

- Tighten the region and add cutouts for fixed HUD elements.
- Lower **Confidence** if valid text is missed; raise it if texture noise is
  recognized.
- Check the English dictionary: `$XDG_DATA_HOME/overglot/lexicon/`.
- Add a custom OCR regex for a repeated game-specific label. Test it on real
  frames; an overly broad pattern can remove part of a line.
- In-place mode drops plate-like and counter-like blocks and applies custom
  filters per block. A valid short label still passes; `min_text_chars` does not
  apply there.
- Run with `RUST_LOG=debug` to see rejected blocks and their signals.

### Japanese text is not rendered

Install Noto Sans CJK JP or another Japanese font. OCR can recognize Japanese
even if the overlay font lacks CJK glyphs, but the translation will show missing
glyphs.

## Translation

### Translation is disabled or asks for a key

Enter a key on the Translation page, or set
`OVERGLOT_TRANSLATION_API_KEY`. The legacy `DEEPSEEK_API_KEY` also works. For a
local endpoint, disable **API key required**. Environment variables override the
stored key; an empty variable is ignored.

### 401 or 403 from the provider

The key is wrong, expired, or not allowed for the model. Verify the base URL and
model name. DeepSeek uses `https://api.deepseek.com` and `deepseek-flash` by
default. A generic endpoint may need a different path or an **Extra body** field.

### 429, 5xx, or timeouts

Overglot retries 429 and 5xx once with backoff, then falls through the chain. A
timeout is shared by all engines for one line. A longer chain needs a larger
`timeout_ms`. If the primary is rate-limited, add a local Ollama or Bergamot
fallback.

### Ollama is unreachable

- Confirm the server runs: `ollama list`.
- Confirm the host, default `http://127.0.0.1:11434`.
- Set a non-empty model, for example `qwen2.5:3b`.
- Check that the model is installed on the server. An unreachable server is a
  normal engine failure and falls through the chain.

### DeepL fails

Check the key. Keys ending in `:fx` use `api-free.deepl.com`; other keys use
`api.deepl.com`. DeepL ignores notes, context, and style. Without a key the engine
fails and the line moves to the next engine.

### Google fails

The public endpoint is unofficial and may rate-limit or change. Treat failures as
normal and keep a fallback engine.

### Bergamot is unavailable

- Press **Download engine** on the Translation page if the binary is missing.
- Download the package for the language pair; `ja→ru` requires both `ja→en` and
  `en→ru` and runs a pivot.
- **Download / repair** fixes damaged files.
- The downloaded engine needs Qt 6, `libarchive.so.13`, glibc 2.34+, and
  libstdc++ 12+. The validated target is Fedora 45 x86_64.
- A deployment can set `OVERGLOT_BERGAMOT_ENGINE` to a custom binary.

## History and other fullscreen sessions

- `overglot history` needs a running pipeline. It cannot open from a standalone
  process.
- The history reader, region picker, and overlay positioning are mutually
  exclusive. Close one before opening another.
- The history is empty after a profile switch or restart; it is memory-only.

## Tray and single instance

- No tray icon: the desktop needs a StatusNotifierItem host. Run
  `overglot settings` instead; capture continues.
- A second instance forwards supported commands to the first one. If the socket
  is stale, Overglot replaces it.
- If settings refuses to close, a field is invalid. Fix it or revert the value;
  the last valid file is preserved.
- A malformed hand-edited `config.toml` is left in place and defaults are used.
  Repair it or move it aside.

## High CPU or input lag

- Lower **Frames per second** to 2 or 1.
- Keep OCR threads at 2; use 4 only with CPU headroom.
- Shrink the region and mask HUD elements.
- Keep **Adaptive OCR** on for dialogue-heavy games; turning it off restores
  fixed-cadence OCR and is the high-CPU choice.
- Lower the **Detector side limit** from 960 if small text still reads correctly.
- Use a smaller translation model.
- Check the GStreamer child with `pidstat -p <gst-launch-pid> 1` or
  `top -H -p <pid>`.

## Collecting diagnostics

Run a terminal build with debug logs:

```sh
RUST_LOG=debug cargo run -p overglot-app
```

Include in a bug report:

- KDE Plasma, KWin, and Fedora versions;
- GPU and monitor layout/scale;
- whether capture, OCR, translation, or overlay is failing;
- exact steps and the status card warning;
- relevant logs with keys and tokens removed.

Do not paste API keys or portal tokens. Overglot redacts registered secrets, but
review logs before sharing.

## Known limitations

- One monitor and one subtitle region.
- KDE Plasma Wayland only; no GNOME, wlroots, X11, HDR, Gamescope, or Steam Deck.
- Fractional scale is approximated.
- Multi-monitor and 150%/200% manual verification are still pending.
- The PP-OCRv6 model license review is pending for bundled packages.
- Live end-to-end validation on the reference machine is still in progress.

Report reproducible issues at
[github.com/ys-kalyakin/overglot/issues](https://github.com/ys-kalyakin/overglot/issues).
