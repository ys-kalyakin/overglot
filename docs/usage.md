# Usage

## Install

Build and install into the user prefix:

```sh
cargo build --release --locked -p overglot-app
packaging/install.sh
```

This installs `overglot` to `~/.local/bin`, a desktop entry, an icon, and the
documentation/licenses. Make sure `~/.local/bin` is on `PATH`. See
[../packaging/README.md](../packaging/README.md) for the install layout,
[../README.md](../README.md#install-from-a-release) for release archives, and
[capture.md](capture.md) for the PipeWire/GStreamer runtime packages.

## First run

Run `overglot` (or launch it from the application menu). Because setup is
incomplete, the settings window opens on the **Setup** page:

1. **Capture permission** — press **Запросить захват**. KDE shows its monitor
   capture dialog once. Select the monitor that shows the game and confirm.
   Overglot stores the portal restore token; later launches normally do not
   show the dialog. The action stays available, so capture can be restarted if
   the stream ends. Selecting a different explicit game monitor later clears
   the old grant; press the action again to choose the new monitor.
2. **Subtitle region** — on the Capture page choose the game monitor, then
   press **Выбрать на экране…**. The fullscreen picker dims the game; drag the
   subtitle rectangle over the live game and press Enter or double-click. Esc
   or a right-click keeps the previous region. Capture permission is not
   required for this step. The region is stored as fractions of the monitor,
   so it survives resolution and scale changes. See
   [region-picker.md](region-picker.md).
3. **Language pair** — on the Translation page choose the source mode
   (`auto`, `ja`, `en`) and target language (default `ru`), add any
   game-specific names or glossary text, and press **Подтвердить языковую
   пару**.
4. **Translation provider** — choose the DeepSeek preset or enter an
   OpenAI-compatible base URL and model. Set
   `OVERGLOT_TRANSLATION_API_KEY` (`DEEPSEEK_API_KEY` is the legacy fallback)
   or enter a key on the Translation page. Local endpoints can set
   `api_key_required = false`. The key is stored in the owner-only config and
   shown only masked.
5. **OCR models** — press **Скачать / восстановить** on the Capture page. The
   app downloads the pinned PP-OCRv6 detection and recognition files, verifies
   their SHA-256 hashes, and enables OCR. Models can be removed later to free
   disk space.

When every item is complete the Setup entry disappears, Overview reports that
setup is complete, and the pipeline starts automatically. There is no separate
"start" button. If a required item becomes unavailable later, the Setup entry
reappears and the pipeline returns to idle.

Region and language confirmation belong to the active profile. Capture
permission, the translation credential, and the OCR models are global, so a new
profile reuses them and asks only for its own region and language pair.

## Game profiles

A profile stores the subtitle region, source and target languages, game
information, dialogue advance mode, translation style, and overlay positioning
(mode, gap, and optional manual coordinates) for one game. The provider,
credential, OCR models, capture monitor, pipeline timing, and overlay appearance
are global.

- Switch from the tray's **Profiles** submenu, the **Profiles** page in
  settings, `overglot profile NAME`, or a launcher wrapper.
- `overglot profiles` lists profiles and marks the active one.
- Creating a profile starts from the global defaults with an unconfirmed region
  and languages. Duplicating a profile copies its overrides and confirmations.
- Switching resets the current dialogue session but keeps the translation
  cache, so returning to a profile can reuse earlier lines.
- To launch a game with a profile, set the Steam launch options to
  `overglot launch --profile "Elden Ring" -- %command%`. The wrapper starts
  Overglot in a detached process if needed, activates the profile, resumes
  capture, and then executes the game. An unknown profile fails before the game
  starts; if Overglot cannot start, the wrapper warns and still launches the
  game.
- Profiles do not change the portal's captured monitor. If the game is on a
  different monitor, grant capture again and re-select the region.

## Playing

- The overlay is a click-through dialogue panel above the game. It can sit
  below or above the OCR region, be centered over it (**Поверх**), or use a
  saved **Вручную** maximum-footprint top-left. The manual panel keeps its
  bottom edge fixed and grows upward, so the newest line stays where you placed
  it. When its maximum footprint is below a horizontally overlapping captured
  region, growth stops at the region's bottom so the panel is not captured
  without exclusion. Adjacent panels never overlap the captured region; an
  overlapping panel is excluded from KWin ScreenCast before its first visible
  draw so OCR never reads the translation. Its width and anchor stay fixed while
  its height grows with the populated history slots and their rendered lines.
  The current entry may exceed `slot_lines` and grow the panel beyond the
  maximum footprint within output space. Empty history slots, unused
  previous-entry capacity, and trailing gaps are not shown.
- The Position card shows whether the effective placement comes from the active
  profile or the global `[overlay]` defaults. **Использовать глобальные
  настройки** clears a profile override, including its manual coordinates, and
  the profile then follows later global changes.
- The newest line is in the bottom slot; older lines dim above it. A line whose
  translation is still pending shows its source text (or an ellipsis, depending
  on `overlay.placeholder`) in its reserved slot. With streaming enabled, the
  slot switches to provisional translated text as deltas arrive; the cleaned
  final translation replaces it.
- Duplicate OCR detections are collapsed, and a line must survive the settle
  time before it is translated. A one-frame OCR false positive is discarded
  instead of entering the dialogue history. Truncated OCR suffixes are jitter.
  A finished translation that repeats the newest visible translation is not
  added as a second row: the older row stays, and the duplicate is dropped even
  when a pending row sits between them. Translations are compared line by line:
  an `A\nA` block renders one `A`, and spacing variants such as `-Нет` / `- Нет`
  count as the same line. A repeat after a different finished translation
  (`A → B (ready) → A`) is still shown.
- Recognized text shorter than `pipeline.min_text_chars` (default 15) is treated
  as noise and never reaches translation or the panel. Lower it to 0 on the
  Advanced page when a game has legitimate short interjections.
- Text that looks like HUD furniture rather than dialogue — short all-caps
  codes, license plates, counters, and minimap labels — is rejected before
  translation even when it passes the length threshold. This keeps numbers in
  the subtitle region from being turned into invented lines.
- Pause/resume, profile selection, settings, region selection, overlay
  positioning, translation history, and quit are available from the tray
  icon. **Position overlay…** opens the same drag session as the Overlay page.
- `overglot settings` opens the same settings window; if the app is already
  running, the request is forwarded to that instance.
- `overglot capture` asks the running instance to start or reconnect capture.
- `overglot pick-region` asks the running instance to open the on-screen
  region picker. With no running instance it opens the picker directly and
  saves a confirmed region in the active profile. See
  [region-picker.md](region-picker.md).
- `overglot history` asks the running instance to open or close the fullscreen
  translation-history reader. Bind it to a key in KDE System Settings →
  Shortcuts → Custom. The reader shows the latest 200 displayed lines with the
  translation and its source, pauses OCR while it is open, and restores the
  overlay when it closes. See [overlay.md](overlay.md).
- `overglot profiles` lists profiles; `overglot profile NAME` selects one
  through the running instance. Selecting a profile sets it active in the
  global config and applies its region, languages, game information, and
  advance mode immediately.
- The overlay appearance (font size, width, history slots, previous-entry
  lines, dimming, placeholder, colors, padding, corner radius) applies without
  restarting. Positioning (placement, gap, manual coordinates) is stored in the
  active profile. Tune both on the Overlay page: the live preview updates
  immediately, presets and per-group resets are available, and the real overlay
  follows after the 500 ms auto-save. Appearance changes recreate the overlay
  once; line updates resize the existing surface when the populated slot count
  or the current entry's wrapped line count changes.
- Changing languages, context, game notes, the provider, or the model changes
  the cache key and applies to the next subtitle. It does not clear the store;
  earlier contexts remain available, and switching back can reuse them.
  Switching profiles also preserves the cache.
- Translations persist across restarts in
  `$XDG_CACHE_HOME/overglot/translations.redb` (fallback
  `~/.cache/overglot/translations.redb`). The hot layer keeps 1,024 entries;
  the store is bounded to 20,000 entries. A repeated line with the
  same exact context is shown without a provider request. To reset the cache,
  stop the app and delete the store file; it is recreated on the next run.
- Changing capture FPS reopens the capture session; the stored token normally
  keeps the dialog hidden.

## Dialogue modes and backlog

Set **Advance mode** to match the game:

- **Manual** — the game waits for the player. The panel scrolls only when the
  source line changes, pending placeholders may stay as long as needed, and no
  minimum display time is forced. Use this for turn-based dialogue, visual
  novels, and any game that waits for a confirm button.
- **Auto** (default) — the game advances on its own. Each translation stays
  visible for at least `min_visible_ms` (default 1 s), and lines that arrive
  faster than translation wait in a queue. The panel may lag behind the game;
  it does not silently drop recognized lines.

The mode is never inferred from subtitle timing. If speech advances faster than
the provider (the DeepSeek preset measures p50 roughly 0.75 s, p95 roughly
1.3 s), several requests run at once
(`translation.max_in_flight`, default 3) and pending lines show placeholders in
recognition order. If the queue reaches `max_pending_lines`, the oldest line
that has not been displayed yet is dropped with an error in the tray/log and a
`display_drops` diagnostic. Raise the concurrency or reduce capture FPS if this
happens often.

A late translation is not thrown away: it fills the slot reserved for its line,
even if newer lines already appeared. After the source disappears, the panel
lingers for `pipeline.linger_ms` so the last lines remain readable.

## Configuration

The global config is `$XDG_CONFIG_HOME/overglot/config.toml`; game profiles are
in `$XDG_CONFIG_HOME/overglot/profiles/<slug>.toml`. The full schema and
defaults are listed in the repository README. The settings window is the
supported editor; it validates the whole document before saving. Settings are
grouped into Overview, Profiles, Overlay, Translation, Capture, and Advanced
pages, with a Setup page while onboarding is incomplete. Valid edits auto-save
after 500 ms and show `Сохранено`, `Сохранение…`, or an inline error; there is
no separate Apply button.

Key paths:

| Path | Content |
|---|---|
| `$XDG_CONFIG_HOME/overglot/config.toml` | Global config, mode `0600` |
| `$XDG_CONFIG_HOME/overglot/profiles/<slug>.toml` | Game profiles, mode `0600` |
| `$XDG_DATA_HOME/overglot/models/ppocrv6` | OCR models |
| `$XDG_RUNTIME_DIR/overglot/control.sock` | Single-instance socket |

## Troubleshooting

### The KDE capture dialog keeps appearing

- The restore token is a grant, not a permanent permission. KDE rejects it
  after a revocation, a portal/compositor update, or when the application
  identity changes. Overglot clears a rejected token and asks once; it never
  retries in a loop.
- Never use the portal's screen-area mode with this app. Overglot requests a
  monitor and selects the subtitle region with the on-screen picker exactly so
  the region dialog does not reappear.
- Open the Capture page in settings and press **Запросить захват** only when
  you are ready to accept the system dialog.
- If the dialog is dismissed, capture stays stopped; press the action again
  when convenient.
- After moving the game to another monitor, select that monitor in settings.
  The old stream stops and the saved grant is cleared; the permission chip shows
  **Нужно новое разрешение**. Press **Запросить захват** to open the dialog for
  the new monitor. Selecting the same monitor or **Авто** keeps the current
  grant.
- If the last successful capture was on a different monitor, the next explicit
  request ignores the saved grant immediately and opens the dialog. If a saved
  grant otherwise restores nothing within about 30 seconds, Overglot closes the
  attempt, clears the token, and asks for a new grant instead of waiting for the
  old two-minute timeout. If the portal returns the wrong monitor, the stream is
  stopped and the status names both monitors.
- A request made while an earlier portal start is still pending replaces that
  attempt: the old session/dialog is cancelled and a fresh request starts. A
  session that produces no first frame within about 10 seconds, or stops
  delivering frames for about 10 seconds without ending, is stopped and its
  grant is cleared. Press **Запросить захват** once to recover; restarting
  Overglot is not required.
- `overglot capture` prints the runtime outcome (started, restore started,
  already active, or the specific error) instead of only confirming that the
  command was sent.
- If the capture action still seems to do nothing, check the settings status
  first: a connection error means the running instance is unreachable, while a
  needs-renewal message means the grant was cleared. Then check the monitor:

  ```sh
  cat /sys/class/drm/card1-DP-1/status
  kscreen-doctor -o
  ```

  `disconnected` (or a connector that keeps flipping) means KWin cannot
  screencast it; fix the cable/port or move the game to a stable monitor. The
  on-screen picker still lets you choose the subtitle region meanwhile; it does
  not need a capture stream.

### No tray icon

The desktop needs a StatusNotifierItem host. On KDE it is part of Plasma's
system tray; check that the applet is enabled. If no host exists, Overglot logs
a warning and keeps running; use `overglot settings` for controls.

### OCR is disabled

Open the OCR models card on the Capture page. `Missing`, `Partial`, or
`Corrupt` means the model files must be downloaded or repaired. A network
failure is reported; retry later. **Удалить модели** frees about 31 MB and
disables OCR until reinstalled.

### OCR shows garbage or the same line twice

Overglot filters control/symbol noise, wrong-script text, degenerate repetition,
and duplicate detection boxes before translation. A newly recognized line is
provisional until the settle time expires; if OCR reports no text or a different
line first, the provisional line is discarded. A repeated line that flickers
around a still-provisional line is collapsed back to the original. A truncated
suffix of the current line is treated as OCR jitter, not a second subtitle.

The pipeline also ignores recognized source text shorter than
`pipeline.min_text_chars` (default 15) before creating a line or requesting a
translation. Lower the value to 0 from the settings window when a game has
legitimate short interjections; raising it filters more OCR garbage.

For game-specific debris that looks like real text — vehicle plates, HUD labels,
or repeated world text — add custom regular expressions in **Дополнительно →
Фильтры OCR**. The list belongs to the active profile, uses Rust `regex` syntax,
and accepts one expression per line (up to 64 expressions, 512 characters
each). Matching is case-sensitive unless the expression starts with `(?i)`.
Every matched fragment is removed from the recognized text before the
minimum-length check, dialogue heuristics, and translation; the rest of the
text continues normally. If nothing remains, the recognition counts as absent
source and no line, translation request, or overlay slot is created.

Example: `(?i)\b[A-Z]{2}\s?\d{4}\b` removes plates such as `LC 5241` from
`GET IN THE CAR LC 5241` and leaves `GET IN THE CAR` to translate. A pattern
that is too broad can delete part of a real line; prefer word boundaries and
match the whole junk token. Empty lines are ignored.

English blocks also pass a conservative lexical check against the installed
English word list before anything is translated: word-shaped texture
hallucinations (for example `IFONFSFNTINFI` or `AMRUL ANCE`) are dropped
before they can reach translation, while valid dialogue, proper names,
numbers, and glued words are preserved. The check fails open and never runs
for Japanese. Rejections are logged at debug level: run `RUST_LOG=debug
overglot` and look for `OCR gibberish filter rejected an English block` lines
with the block text and its coverage/anchor/shape signals. See `docs/ocr.md`
for the exact thresholds and provenance.

If garbage still appears, tighten the subtitle region so it contains only the
dialogue box, and check the diagnostics counters `transient_lines_dropped`,
`duplicate_lines_suppressed`, `duplicate_outputs_suppressed`,
`short_text_ignored`, `truncated_variants_suppressed`,
`filter_fragments_removed`, and `filtered_text_ignored`. A recognition emptied
by a custom filter reports the skip reason `filtered`. Raising `ocr.confidence` can remove weak fragments, but
may also drop valid short interjections. Text that looks like real words but is
not a subtitle (for example a HUD label or plate) should be handled with a
custom filter or by moving the region away from it. To see exactly what a
custom filter removed, run `RUST_LOG=debug overglot` and look for
`custom OCR filter removed a fragment` lines with the pattern and matched text.

If the panel appears to lag one repeated line behind the source, this is
intentional. When a finished translation repeats the last displayed rendered
line, the panel keeps the existing row instead of adding a second copy;
`duplicate_outputs_suppressed` counts fully removed lines. Adjacent identical
lines inside a multi-line translation are collapsed before display, and
whitespace-only variants count as the same line. A cached repeat is removed
before it is displayed, while an uncached provider repeat may show its
placeholder briefly before the duplicate is removed. A repeat after a different
finished translation (`A → B (ready) → A`) is still displayed.

- `OVERGLOT_TRANSLATION_API_KEY` overrides the config key; `DEEPSEEK_API_KEY`
  is the legacy fallback. A key set in the environment makes the config key
  irrelevant.
- Timeout, rate-limit (429), and 5xx errors are surfaced in the tray and logs.
  The pipeline hides the old translation rather than showing a blank box.
- Check `RUST_LOG=debug overglot` for the pipeline stage that failed. Secrets
  are redacted from log output.
- `OVERGLOT_NO_SETTINGS=1` is a developer switch: it stops the runtime from
  auto-opening the settings window when setup is incomplete. Use it for
  headless runs and scripted smoke tests where no window can open.

### The overlay is not visible

- Confirm the session is KDE Wayland with `zwlr_layer_shell_v1`; X11 and GNOME
  are unsupported.
- A calibration error means the portal stream could not be matched to an
  output. Capture stays available for diagnostics; the overlay is deliberately
  hidden rather than drawn misaligned.
- If the configured gap/region leaves no valid position above or below the
  subtitle area for the maximum panel height, adjacent placement fails and the
  overlay stays hidden. On the Overlay page, reduce the font size or width,
  reduce the number of previous lines, move the region, or choose **Поверх** or
  **Вручную**. History slots and previous-entry lines still determine the
  maximum footprint used for placement; the newest entry can then grow beyond
  that footprint within the output space. The live preview reports the same
  placement error.
- **Поверх** and overlapping **Вручную** positions require KWin scripting and
  `Window.excludeFromCapture`. If they are unavailable, the app reports that
  overlap needs capture exclusion and keeps **Снизу**/**Сверху** working.
- On a single-monitor 100% setup the default region and style work. Fractional
  150/200% alignment is covered by unit tests but the manual KDE check is
  pending; treat it as unverified.

### High CPU during a game

- Lower `capture.fps` (for example from 4 to 2).
- Keep OCR threads at 2 if the game is CPU-bound; 4 threads lower OCR latency
  at the same total CPU but compete more with the game.
- OCR runs only when the frame gate sees a change; a static subtitle area
  should be cheap.

### Single instance / settings will not open

If `overglot settings` says another instance is running but no window appears,
check the tray; the request may have arrived while the previous settings window
was still closing. Wait a moment and try again. A stale socket is removed
automatically on the next launch.

## Privacy

Frames stay on the machine and are processed by the local OCR engine. Only the
recognized text, the target language, the limited previous-line context, and
the configured game notes are sent to the configured translation engine:

- `openai` and `ollama` receive the full prompt (context, notes, style); a
  local Ollama server keeps that text on the machine.
- `deepl` and `google` receive only the recognized text and the language pair.
- `bergamot` runs entirely offline; nothing leaves the machine.

Selecting `deepl` or `google` adds that third-party service as a text
recipient; enable them only if that is acceptable. Images are never uploaded.
Downloads of OCR models, Bergamot model packages, and the prebuilt Bergamot
engine are the only other network traffic.

When a fallback chain is configured, a line may be sent to more than one
enabled engine: the primary first, then the next engine when the attempt
fails.

## Live verification checklist

- Open the translation-history reader from the tray and with `overglot history`
  over a fullscreen game. Verify paging with Up/Down, PgUp/PgDn, Home/End, and
  the wheel; Esc, Enter, and right-click close it and return input to the game;
  the latest overlay panel returns; a request is refused while the region
  picker or positioning session is open; switching the game profile clears the
  list; and changing the interface language updates the reader while it is
  open.

## Current limitations

- KDE Plasma 6.7+ on Wayland only; one captured monitor and one subtitle
  region per profile. Profiles do not change the portal's captured monitor.
- Fractional scale alignment has unit coverage but the manual 150/200% check
  is pending.
- Multi-monitor selection is matched from the portal stream; a manual
  dual-monitor check is pending.
- Live provider latency, streaming time-to-first-token, and the full end-to-end
  run require a real endpoint and one portal grant; see `docs/performance.md`.
- The Bergamot engine binary is not bundled: offline translation works only
  after **Скачать движок** installs the pinned `translateLocally` build and the
  pair's model packages are downloaded. A deployment can replace the model
  catalog (`OVERGLOT_BERGAMOT_REGISTRY`) or the engine catalog
  (`OVERGLOT_BERGAMOT_ENGINE_REGISTRY`), and a user can supply a binary through
  `OVERGLOT_BERGAMOT_ENGINE`.
- Duplicate/noise filtering has unit and fixture coverage; a live game-session
  check of both blank and active subtitle regions remains pending.
