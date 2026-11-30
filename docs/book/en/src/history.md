# Translation history

The history reader shows the latest subtitle lines that reached the overlay.
Open it while playing to re-read a line you missed, then close it and continue.

## Opening the reader

Use any of these:

- tray menu → **Translation history…**;
- `overglot history`;
- a custom desktop shortcut bound to `overglot history`.

The command toggles the reader: a second call closes it. It is forwarded to the
running instance, so a pipeline must already be active; history lives in memory
and is not available in a standalone process.

The reader opens on the game monitor and selects the newest entry.

## What it shows

The reader lists up to the last **200** lines that entered the overlay. Each row
contains:

- the translated text as the primary line;
- the recognized source text below it in a smaller, dimmed style;
- a warning marker when the translation failed.

Failed translations keep their source text, so you can still read what was
recognized. An empty history opens an empty state instead of failing.

The list is a snapshot of runtime memory. It survives pause and settings changes,
but it is cleared when the game profile changes or Overglot exits.

## Controls

| Action | Result |
|---|---|
| Up / Down | Move one entry |
| Page Up / Page Down | Move one page |
| Home / End | Jump to the oldest / newest entry |
| Mouse wheel | Scroll |
| Esc | Close |
| Enter | Close |
| Right-click | Close |

The reader is modal on the game monitor: it takes keyboard and pointer input
while open, so the game does not receive those keys or clicks. Closing releases
input and lets the game regain focus.

## While the reader is open

- OCR frame forwarding is paused.
- The passive overlay is hidden.
- Translations that were already in flight finish and appear in the list.
- The reader needs no KWin capture exclusion because recognition is paused.
- Closing restores the latest available overlay panel.

If the compositor closes the reader surface or the game output disappears, the
session reports an error and the overlay is restored.

The reader is mutually exclusive with the region picker and the overlay
positioning session. Only one of these fullscreen sessions can be open at a
time.

## Privacy

The reader is memory-only. Records are never written to disk or to logs, and no
images are stored. Deleting the process or switching profiles removes them.
The persistent translation cache is separate and contains only text; see
[Privacy](privacy.md).

## Troubleshooting

- `overglot history` returns “history unavailable”: no pipeline is running, or
  the active instance cannot open a layer-shell session on the game output.
- The reader does not appear on the expected monitor: the game monitor setting
  decides the output; check [Capture](capture.md).
- The list is empty: no line has entered the overlay yet, or the profile was
  switched and cleared the history.
