# Using Overglot

Start Overglot before or after the game. If this is the first run, complete the
[setup checklist](first-run.md) first. Once setup is complete, the pipeline
starts automatically and the tray icon appears.

## During play

The overlay is a click-through dialogue panel. It never takes mouse or keyboard
input, so the game keeps focus.

- The newest translation is at the bottom of the panel.
- Previous lines stay above it and are dimmed.
- The panel keeps a fixed width and placement anchor. The newest line may wrap
  and grow the panel; it never jumps to the other side of the screen.
- A line that is still being recognized or translated reserves its slot. It can
  show the recognized source text or an ellipsis, depending on the profile.
- With a streaming provider, provisional text appears while the reply is still
  arriving. The final translation replaces it in the same slot.
- Settling reduces flicker: a line is translated only after it has been stable
  for a moment. A line that disappears before that is not translated.
- Duplicate and near-duplicate OCR detections are collapsed. A late translation
  fills its reserved slot instead of being dropped.
- Short or implausible text and HUD-like fragments are filtered before
  translation. In-place mode applies custom filters and the dialogue-plausibility
  gate to each recognized block and ignores the panel-only minimum length.

The number of previous lines and the number of lines per entry are controlled
by **History slots** and **Lines per entry** on the Overlay page. A value of
`0` history slots leaves only the current line.

## Dialogue modes

The **Translation** page contains two behavior choices:

- **Advance mode: Auto** — Overglot keeps each translation visible for at least
  the configured minimum time, then advances. Late results are queued instead of
  lost.
- **Advance mode: Manual** — a new line does not replace the current one until
  you advance. The panel can show a pending count when lines are waiting.
- **Text reveal: Typewriter** — waits for the subtitle to finish appearing
  before recognizing it. This avoids translating half-typed lines.
- **Text reveal: Instant** — translates the first stable frame it sees. Use it
  for games that draw subtitles in one step or for lower latency.

The exact settle timings are available in
[Configuration](configuration.md#pipeline). **Static content idle** is a
per-profile switch that stops OCR when the captured scene stays unchanged; it is
useful for dialog screens but can delay a line if the game animates background
elements.

## Tray menu

While Overglot is running, the tray icon shows the current state:

- **Capturing** — frames are arriving.
- **Translating** — a translation request is in flight.
- **Showing translation** — the overlay has content.
- **Paused** — capture processing is paused.
- **Idle** — the pipeline is waiting for a changed frame or setup.
- **Error** — the last operation failed; the settings window has details.

The menu contains:

- **Pause** / **Resume**.
- **Select subtitle region…**.
- **Translation history…**.
- **Settings…**.
- **Position overlay…** (when the overlay is available).
- **Quit**.

If the desktop does not provide a StatusNotifierItem host, the tray icon does
not appear. Run `overglot settings` instead; capture continues without the tray.

## Commands

The installed binary has one entry point; the first argument selects a command:

| Command | What it does |
|---|---|
| `overglot` | Starts the pipeline, overlay, and tray. Opens Setup if needed. |
| `overglot doctor` | Runs read-only environment and setup checks. |
| `overglot settings` | Opens the settings window. Works without a running pipeline. |
| `overglot capture` | Asks a running instance to start capture and prints the outcome. |
| `overglot pick-region` | Opens the fullscreen region picker. |
| `overglot history` | Opens or closes the translation-history reader. |
| `overglot profiles` | Lists profiles and marks the active one. |
| `overglot profile NAME` | Activates a profile in a running instance. |
| `overglot launch --profile NAME -- %command%` | Activates a profile, starts Overglot if needed, and launches the game. |

`settings`, `capture`, `pick-region`, and `history` are forwarded to an existing
instance through the single-instance socket. `settings` and `pick-region` can
also run on their own; `history` needs a running pipeline because the history is
kept in memory.

The first instance owns capture and the overlay. A second process cannot start a
second capture session; it can only send the supported commands to the first
one.

### Diagnosing the environment

`overglot doctor` runs read-only checks and prints one line per check. It never
opens a portal dialog, starts capture, downloads models, writes configuration,
or contacts a translation provider.

```text
[ok]       session       KDE Plasma Wayland
[failure]  gstreamer     missing plugin fdsink
           fix           install the GStreamer base plugins
doctor: 12 check(s), 11 ok, 0 warning(s), 1 failure(s)
```

Each check has a stable identifier: `session`, `portal`, `gstreamer`, `config`,
`ocr-models`, `lexicon`, `fonts`, `translation`, `capture-grant`, `outputs`,
`layer-shell`, and `overlay`. The status is `ok`, `warning`, or `failure`.
Warnings mean Overglot can still run with a caveat; failures mean a required
piece is missing.

Exit codes are `0` when no required check fails (warnings are allowed), `1` when
at least one required check fails, and `2` for an unsupported doctor option.
Include the failing identifiers and their messages in a bug report.

### Launching a game with a profile

Use `launch` in a Steam launch option, a desktop entry, or a script:

```sh
overglot launch --profile "Elden Ring" -- %command%
```

Overglot starts detached if it is not running, activates the profile, resumes
the pipeline, confirms capture, and only then starts the game. If the profile
does not exist, resume is rejected, or capture cannot start, Overglot exits
before launching the game. If Overglot itself cannot be started, it warns and
still launches the game.

### Pausing

Pause stops sampling and hides the passive overlay without closing the portal
session. Resume continues with the same grant and region. Switching profiles
resets the current dialogue session but keeps the translation cache.

## History shortcut

The history reader has no global shortcut by default. Bind `overglot history` to
a key in your desktop's custom shortcuts. While the reader is open, OCR pauses,
the passive overlay is hidden, and translations already in flight finish. Close
the reader to return to the game.

## Known limits

- Only one monitor and one subtitle region can be captured at a time.
- The overlay is a single style for all games; per-game profiles change its
  placement and content, not its font rendering technology.
- Fractional scale factors are approximated with the nearest integer buffer
  scale, so the panel can look slightly soft at 150% or 175%.
- The game monitor must remain connected. A monitor that drops off the bus
  cannot be captured until it returns.
- Gamescope, Steam Deck, X11, GNOME, and wlroots sessions are not supported.
