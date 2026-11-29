# Design

## Context

See `proposal.md` for motivation. The constraints that shape the approach:

- The passive overlay is one click-through `zwlr_layer_shell_v1` surface with
  no input region and at most `history_slots + 1` slots. It cannot be scrolled
  or made interactive without changing its contract.
- Two existing sessions already provide fullscreen interaction over a game:
  the region picker and the overlay positioner. Both use a dedicated Wayland
  connection, `Layer::Overlay`, `KeyboardInteractivity::Exclusive`, shared
  memory buffers, and a `try_result` poll loop.
- The runtime pauses OCR frame forwarding while either session is active, hides
  the passive overlay, and restores the latest available panel afterwards
  (`crates/overglot-app/src/runtime/capture.rs`).
- The runtime owns the pipeline. `Pipeline::clear_dialogue`, `region_changed`,
  and `settings_changed` reset dialogue state, and `visible` is bounded by the
  overlay slot count. Neither the visible history nor `context` can serve as a
  browsable history.
- The settings window is a separate process with a one-line control protocol
  and no pipeline data. Its normal Wayland window is not a reliable surface for
  a fullscreen game.
- The project deliberately has no global hotkey facility; tray actions and CLI
  commands are the established entry points (`pick-region`, `profile`).

## Goals / Non-Goals

**Goals:**

- Keep a bounded, in-memory history of dialogue lines the user actually saw,
  including translations that finish after the line left the overlay.
- Provide a readable fullscreen reader over the game with paging and scrolling.
- Reuse the existing layer-shell, shared-memory, text-rendering, and control
  socket infrastructure.
- Preserve the passive overlay's click-through behavior and the existing
  pause/forwarding semantics.

**Non-Goals:**

- Persisting history to disk, exporting it, searching it, or editing entries.
- A built-in global hotkey or a settings-window history page.
- A always-on live history sidebar that keeps recognition running.
- Refactoring the existing picker and positioner into a shared session module.

## Decisions

### D1: Runtime-owned ring buffer fed by pipeline history actions

Add a `HistoryBuffer` in `overglot-app` (new `history.rs`) with a
`VecDeque<HistoryEntry>` capped at 200 entries (a constant, not a config key).
`HistoryEntry` lives in `overglot-core`: recognized source text, an optional
finished translation, and a state (`Pending`, `Ready`, `Failed`). The buffer
locates records by the line's `seq` so updates do not depend on text identity.

The pipeline emits a new `PipelineAction::History(HistoryEvent)`:

- `Displayed { seq, source, translation }` when a line is pushed into
  `visible`; it carries a translation that completed while the line waited in
  the display queue.
- `Translated { seq, translation }` when `fill_line` finishes a line.
- `Failed { seq }` when `mark_line_failed` marks it.

The runtime applies these events to the buffer. If the reader is open, it also
pushes the new entry list to the reader.

Why not keep the ring inside `Pipeline`? A pipeline-owned ring would be wiped by
`settings_changed`/`region_changed`, while history must survive those resets.
Why not derive history from `ShowPanel`? Panels contain only the current
visible slots, so lines evicted from the overlay would be lost. Why not use the
translation cache? It is keyed by translation context and is not chronological.

Retention: pause/resume and settings changes keep the buffer; a game-profile
change clears it; process exit drops it. Because the pipeline's generation
guard discards results from a previous profile, no stale result can repopulate
the cleared buffer.

### D2: A dedicated fullscreen history session in `overglot-overlay`

Add `crates/overglot-overlay/src/history.rs` with a `HistorySession` modeled on
`picker.rs` and `positioner.rs`. The session creates a fullscreen layer surface
on the game output with a dim backdrop and an exclusive keyboard, renders the
reader, handles navigation, and reports `Closed` through `try_result`.
A command channel accepts updated entries and the resolved interface language
while the session is open.

A third copy of the Wayland session scaffold is accepted for this change: the
reader must follow the proven picker/positioner path, and refactoring both
working sessions into a shared module would widen the risk. A follow-up change
can extract the common scaffold once the reader has settled.

Alternatives considered and rejected:

- **Settings-window page:** a separate process, no history data, a one-line
  protocol, and no guaranteed visibility over a fullscreen game.
- **Paging the passive overlay:** at most five cramped slots, no source text,
  and it still needs a separate keyboard-grab surface.
- **An always-on sidebar:** useful later, but it needs live updates, nontrivial
  input-region handling, and a different placement policy.

### D3: A history-specific renderer, not the slot panel

Add a small `render_history` path to `overglot-overlay/src/layout.rs`. Rows are
variable height: the translation is shaped with the overlay font size and
primary color, the source with a smaller (about 0.7x) and dimmed style, and a
failure marker replaces the translation. A row gap separates entries. The panel
uses the overlay background, corner radius, and padding, is centered on the
output, is at most `max_width_px` wide, and is limited to the output height
minus a margin. The header shows the title, the page indicator with the total
count, and the close hint; an empty buffer renders an empty state.

Paging is computed from the measured row heights: Up/Down moves one entry,
PgUp/PgDn one page, Home/End jump to the oldest/newest entry, and the wheel
moves a few entries. The reader opens at the newest entry. The whole page is
re-rendered on a change; there is no incremental damage tracking because this
surface updates rarely.

Reusing `render_panel` with a fixed slot count was rejected: it truncates long
translations to `slot_lines`, cannot style the source separately, and cannot
grow the page beyond the overlay maximum.

### D4: Runtime lifecycle and mutual exclusion

Add an `ActiveHistoryReader` trait in `overglot-app` (mirroring `ActivePicker`)
and a `history_reader: Option<Box<dyn ActiveHistoryReader>>` field. Open flow:

1. Refuse if the picker or positioner is active; report the conflict.
2. Toggle closed if the reader is already open.
3. Resolve the game output with the same policy as the picker/positioner.
4. Build the initial entries from the buffer, hide the passive overlay, and
   start the session.

`poll_capture`'s forwarding gate gains `self.history_reader.is_none()`. Closing
the reader restores `latest_panel` when the pipeline still has one and resumes
forwarding only if the pipeline was not paused before the reader opened (the
existing gate plus the paused flag already express this).

A profile switch while the reader is open closes the reader and clears the
buffer. A language change while it is open updates its labels through the
session command channel. Shutdown cancels the session before the overlay is
destroyed.

### D5: Entry points and control protocol

Add `ControlCommand::History` (`history`) to `overglot-settings`. The runtime
toggles the reader and replies `Ok` or `Error`. Add an `overglot history` CLI
command in `main.rs`; it forwards the command and exits, and reports that
Overglot is not running when no socket accepts it. There is no standalone
reader mode.

Add `TrayAction::ShowHistory` and a localized tray item. The item sits with the
other overlay actions and closes the reader when it is already open. The
settings window gains no history UI.

### D6: Localization and diagnostics

New `overglot-i18n` keys cover the tray action, title, close hint, page
indicator, pending/failed markers, empty state, conflict messages, and
unavailable-output/surface errors. The reader renders them with the runtime's
resolved `Language`. Technical log lines and CLI error text remain English,
consistent with the other commands. Opening and closing the reader and any
surface failure are logged at debug/warn level; no translated text or source
text is logged.

## Risks / Trade-offs

- **OCR is paused while reading.** Auto-advancing dialogue that appears during
  a reading session is not recorded. Mitigation: this is an explicit,
  temporary session like positioning; the reader is for reviewing rather than
  playing. A live sidebar remains a separate future change.
- **Third copy of the Wayland session scaffold.** Mitigation: keep it close to
  the proven picker/positioner pattern and extract a shared session module in a
  follow-up; do not refactor working surfaces in this change.
- **Reader dimensions depend on the overlay style.** A narrow `max_width_px`
  makes the reader narrow. Mitigation: reuse the user's configured style so the
  reader matches the overlay, and document that the width follows it.
- **Keyboard exclusivity pauses some games and hides their input.** This is the
  same contract as the positioning session; Esc/Enter/right-click returns
  input, and the game does not receive the closing key.
- **Translation results arriving while the reader is open.** They update the
  buffer and the visible page; the record is ignored if it was evicted from the
  buffer, and stale profile results never reach it.
- **Compositor closes the surface** (output removed, session change).
  Mitigation: `try_result` returns `Closed`, the runtime clears the field and
  restores the overlay.
- **Memory growth.** Mitigation: fixed 200-entry cap, plain strings only.

## Migration Plan

No configuration or data migration. The feature is additive and memory-only;
removing the tray/CLI entry points is a complete rollback, and no files need
cleanup. The reader is unavailable on sessions without layer-shell, which is
already an unsupported environment for the overlay itself.

## Open Questions

None that affect the specs, approach, or task breakdown. The exact capacity
(200), source-text scale (0.7x), and wheel step (a few entries) are tuning
constants to validate during implementation.
