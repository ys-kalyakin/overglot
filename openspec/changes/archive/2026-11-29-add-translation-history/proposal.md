# Proposal

## Why

The overlay keeps only the current line and up to four previous ones; older
translations are evicted and cannot be reopened. A player who misses a line, or
wants to re-read earlier context, has no way to inspect the session's recent
translations without leaving the game. The translation cache is keyed by
translation context and is not chronological, so it cannot act as a history.

## What Changes

- Add a bounded in-memory session history of recent translated lines. Each
  record keeps the recognized source text, the finished translation or a
  failure marker, and is filled as lines enter the visible dialogue and as
  their translations arrive.
- Add a fullscreen, keyboard-driven history reader over the game. It is opened
  from the tray and by an `overglot history` command, lists the buffered
  entries with paging and scrolling, and closes with Esc, Enter, or a
  right-click.
- While the reader is open, pause OCR frame forwarding, hide the passive
  overlay, and restore the latest panel when the reader closes, matching the
  existing region-picker and positioning sessions.
- Add the tray action, the control-socket command, and the command-line
  entry point. A second open request closes the reader.
- Retain history across pause and settings changes; clear it on a game-profile
  switch and on application exit. History is never written to disk.
- Localize the reader, tray action, command feedback, and empty/error states.

Out of scope for this change:

- A persistent transcript or journal on disk, export, search, or copy actions.
- Built-in global hotkeys; users can bind `overglot history` in their desktop.
- Changing the passive overlay's click-through or non-interactive behavior.
- Editing, deleting, or re-translating individual history entries.

## Capabilities

### New Capabilities

- `translation-history`: Bounded in-memory session history of translated
  dialogue and the in-game reader that lets the user browse it.

### Modified Capabilities

- `subtitle-overlay`: Permit a second temporary fullscreen session for the
  history reader and define how the passive overlay is hidden and restored
  around it.
- `app-settings`: Add the history action to the tray menu and its status
  behavior.
- `ui-localization`: Include the history reader, tray label, and command
  feedback in localized user-facing text.

## Impact

- **Affected code:** `overglot-app` runtime (history buffer, tray action,
  control command, CLI), `overglot-overlay` (reader surface, rendering, input),
  `overglot-core` (history record type), `overglot-settings` (control command),
  and `overglot-i18n` (new labels). The pipeline emits history records at the
  points where lines are displayed, translated, or failed.
- **APIs:** One new control-socket command, `history`; no configuration keys.
- **Dependencies:** None added. The reader reuses the existing Wayland
  layer-shell, shared-memory, text-rendering, and control-socket stacks.
- **Data:** History is bounded in memory, cleared on exit, and never logged or
  persisted; privacy documentation is updated accordingly.
- **Documentation:** README, `docs/overlay.md`, `docs/settings.md`, and
  `docs/security.md` gain the reader, its controls, and the in-memory retention
  contract.
