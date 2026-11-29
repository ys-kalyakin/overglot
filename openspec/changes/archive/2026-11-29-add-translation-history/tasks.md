# Tasks

## 1. History data and pipeline events

- [x] 1.1 Add `HistoryEntry` and `HistoryState` to `overglot-core` with constructors for pending, ready, and failed records and re-export them from the crate root; verify `cargo test -p overglot-core` passes with unit tests for each state.
- [x] 1.2 Add `HistoryBuffer` in `overglot-app/src/history.rs` with a 200-entry cap, insert-by-seq, update-by-seq, ordered snapshot, and clear; verify unit tests cover capacity eviction, late updates, unknown seq, and clearing.
- [x] 1.3 Emit `PipelineAction::History` events from the display, translation-success, and translation-failure paths, carrying a translation that finished while the line was queued; verify pipeline tests cover displayed, queued-then-translated, late, failed, and filtered/duplicate cases.
- [x] 1.4 Apply history actions in the runtime into the buffer and push updates to an open reader; verify runtime tests cover insertion, update, and a no-op for an unknown seq.
- [x] 1.5 Preserve history across pause and settings/region resets and clear it on a game-profile change and shutdown; verify runtime tests for each transition.

## 2. Reader view, rendering, and session

- [x] 2.1 Add `HistoryView` with measured row heights, visible-page computation, and scroll commands (one entry, page, ends, wheel step); verify unit tests cover short and long entries, an empty list, and opening at the newest entry.
- [x] 2.2 Add the reader's `overglot-i18n` keys (title, close hint, page indicator, pending, failed, empty, conflict, unavailable) in Russian and English; verify the catalog compiles and a test resolves every new key in both languages.
- [x] 2.3 Add `render_history` to `overglot-overlay/src/layout.rs` that renders the header, page indicator, translation rows, source text, failure marker, and empty state with the overlay colors and font; verify pixel/layout tests for translation-over-source order, wrapping, truncation, and width/height clamps.
- [x] 2.4 Add `HistorySession` in `overglot-overlay/src/history.rs` with its own Wayland connection, fullscreen `Layer::Overlay` surface, exclusive keyboard, dim backdrop, shared-memory buffers, and a `try_result` close outcome; verify it compiles and a session outcome test returns closed on cancel.
- [x] 2.5 Wire rendering, keyboard/wheel/right-click input, and the update/language command channel into the session; verify key-mapping and redraw tests plus a smoke render of an empty and a populated page.
- [x] 2.6 Add the `ActiveHistoryReader` runtime trait and fake, `start_history`/`poll_history`, overlay hide/restore, and toggle behavior; verify runtime tests for open, close, restore, toggle, and mutual exclusion with the picker and positioner.
- [x] 2.7 Pause OCR frame forwarding while the reader is open and restore the behavior that was in effect before it opened; verify runtime tests for the unpaused case, the paused-before-open case, and in-flight translation updates.
- [x] 2.8 Handle a profile switch and an interface-language change while the reader is open, and report unavailable output or surface errors without changing the overlay state; verify runtime tests and the localized error scenarios.

## 3. Entry points

- [x] 3.1 Add `ControlCommand::History` encoding and parsing and a runtime handler that toggles the reader; verify protocol round-trip tests and a runtime control test for open and close.
- [x] 3.2 Add the `overglot history` command, help text, and the no-running-instance error; verify by running `cargo run -p overglot-app -- history` with and without a running instance.
- [x] 3.3 Add the tray action and menu item with its Russian and English label before Settings; verify tray menu tests and the live language-change behavior.
- [x] 3.4 Return actionable control errors for reader conflicts and unavailable surfaces and print them from the CLI; verify runtime tests and the CLI error output.

## 4. Documentation

- [x] 4.1 Document the reader in `README.md` and `docs/overlay.md`: entry points, controls, retention, OCR pause, and profile clearing; verify every documented command and link resolves.
- [x] 4.2 Update `docs/settings.md` with the tray action and the `history` control command, `docs/security.md` with the in-memory and not-logged contract, and `docs/usage.md` with the reader end-to-end check; verify the control table matches the protocol and the checklist names the reader.

## 5. Integration verification

- [x] 5.1 Run `cargo fmt`, `cargo check --workspace`, and `cargo test --workspace`; verify all commands exit successfully and formatting leaves no diff.
- [ ] 5.2 On the KDE target, verify the reader over a fullscreen game from the tray and `overglot history`, paging and wheel input, Esc close and focus return, overlay restore, conflict with the picker and positioner, profile-switch clearing, and live language change; record the results in the change notes or PR.

## Workflow follow-up

- Archive the change after review and end-to-end verification.
