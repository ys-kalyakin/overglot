# Design

## Context

See `proposal.md` for motivation and the spec deltas for the behavioral contract. The current implementation is a single-line pipeline: `Pipeline` keeps one `CurrentText`, `TranslationService` keeps one `JoinHandle`, `OverlayHandle::show(&str)` renders a strip sized to the text, and `place()` chooses `below` or `above` on every call. The main specs already define the established MVP behavior; this change replaces the stale-display and single-in-flight parts.

The constraints that shape the design:

- The overlay must stay outside the captured region, so a larger fixed panel still needs placement validation.
- The game loop cannot be paused by the application. A line may disappear before its translation is ready.
- DeepSeek is the only network dependency and has a p50/p95 latency of roughly 0.75/1.3 s with a 5 s timeout.
- The layer-shell surface should not be resized or moved per line; KWin applies geometry changes asynchronously and a content-driven resize is what makes the strip jump today.

## Goals / Non-Goals

**Goals:**

- Make the panel geometry independent of line content.
- Reserve a visible slot for every recognized line before its translation exists.
- Preserve lines that complete after their source is gone, rather than discarding them.
- Support manual and auto pacing through one explicit setting, without inference.
- Keep DeepSeek requests concurrent enough that OCR is not blocked on translation.
- Keep the display ordered and bounded, with explicit diagnostics when the backlog cannot keep up.

**Non-Goals:**

- Automatic mode detection from subtitle timing.
- Per-game profiles or automatic game identification.
- Streaming partial translations into the panel.
- Batching multiple lines into one provider request.
- Changing capture, OCR models, or the translation prompt structure.
- Animated transitions; the first version may switch slots instantly.

## Decisions

### 1. Fixed dialogue panel, not a text-sized strip

`OverlayStyle` gains the panel shape:

- `history_slots`: number of previous lines kept above the current line. Default 2, so the panel has three entries: current + two previous.
- `slot_lines`: maximum text lines per entry. Default 2.
- `previous_alpha`: dimming for history entries. Default about 0.5.
- `placeholder`: `source`, `dots`, or `none`. Default `source`.
- The existing `max_width_px` becomes the fixed panel width, clamped to the output width.
- `max_lines` is deprecated. Old configs load with defaults for `slot_lines`; the field is ignored with a warning.

The panel size is computed once:

```text
slot_height = slot_lines * line_height + slot_gap
panel_height = (history_slots + 1) * slot_height + 2 * padding
panel_width = min(max_width_px, output.logical_width())
placement = place(output, region, panel_width, panel_height, style)
```

`place()` is called only when the style, output, capture region, or overlay backend changes. `LayerShellHandle` no longer calls `set_size`/`set_margin` per `show`; it keeps the surface at the fixed size and position for the life of the surface. A hidden panel is a transparent buffer of the same size, not a 1x1 surface at the origin.

Alternative considered: keep a content-sized strip and reserve height only for the current translation. Rejected: width and height would still change per line, and the `below`/`above` flip remains.

Alternative considered: a full-output transparent surface with text positioned inside. Rejected for the same reason as the MVP design: compositing cost and the risk of hurting direct scanout.

### 2. Slots are assigned at recognition, filled by translation

The pipeline keeps lines, not one current string:

```text
Line {
    seq: u64,              // recognition order
    revision: u64,         // bumped on typewriter growth
    source: String,
    translation: Option<Result<String, TranslationError>>,
    state: Pending | Ready | Failed,
    first_seen_ms: u64,
    visible_since_ms: Option<u64>,
}
```

On a stable OCR result:

- If the text is growth of the newest line, update `source`, bump `revision`, cancel that line's in-flight request, and keep its slot.
- Otherwise allocate a new `Line` with the next `seq`, set `state = Pending`, and try to put it into the visible history in recognition order.

A pending line carries the source text as its placeholder (or `…`/empty per config). The overlay renders the placeholder in the slot immediately. When the translation arrives, the same slot is re-rendered with the translation; no geometry change occurs.

The visible history is a bounded prefix of the recognized lines. A line can be evicted from the top only when it is `Ready` (or `Failed`) and, in auto mode, has been visible for `min_visible_ms`. If the oldest line is still `Pending`, newer lines wait in the display queue instead of being silently dropped. This is the mechanism that guarantees every displayed line has had its turn.

Alternative considered: show only placeholder slots for pending lines but let translations replace them from any order. Rejected: the panel order would no longer match the dialogue; the queue keeps recognition order.

### 3. Explicit `advance_mode`

Add `[dialogue] advance_mode = "auto" | "manual"` with default `auto`. The mode is read from config and never inferred from OCR timing.

**Manual**

- The game waits for input; the panel scrolls only when the source line changes.
- No minimum display time is enforced. A queued line advances as soon as the oldest visible line is ready.
- A pending placeholder may stay indefinitely; it tells the player to wait before advancing.
- If the player advances faster than translation, the display queue grows and the panel lags, but the order is preserved.

**Auto**

- The game advances on its own; the panel follows the source changes.
- A ready line is evicted from the history only after `min_visible_ms` (default 1000 ms) so a just-arrived translation is not wiped out.
- When translations lag, the queue grows and the panel lags; it does not drop lines silently.
- The queue is bounded by `max_pending_lines` (default 12). On overflow, the pipeline reports an error and drops the oldest not-yet-displayed line, incrementing a diagnostic counter. This is an explicit safety valve, not the normal path.

The mode changes only scheduling policy, not the panel model or the translation model. This keeps one implementation and makes the setting easy to verify.

Alternative considered: adaptive detection from line lifetime. Rejected because the application cannot observe the game's input; a fast manual reader looks like an auto-advancing game. The explicit setting is the only reliable signal.

### 4. Concurrent translation requests

`TranslationService` changes from one `current: JoinHandle` to a bounded pool:

```text
in_flight: HashMap<(seq, revision), JoinHandle<()>>
queued: VecDeque<LineRef>
max_in_flight: usize     // [translation] max_in_flight, default 3
```

- When a line becomes stable, the scheduler starts it immediately if a request slot is free, otherwise appends it to `queued`.
- Results are tagged with `seq` and `revision`, not just a global generation. A result is accepted only if that line still exists and its revision matches; otherwise it is late and may still be cached when the session is unchanged.
- When a line grows, abort only its own request and schedule the new revision after the next settle.
- When a different line becomes current, do not abort the old request. On completion, cache it and fill the old line's slot.
- Pause, shutdown, settings reset, and region change abort the whole pool and clear the display queue.
- On `TranslationError`, mark that line `Failed`, release the request slot, start the next queued line, and keep the panel usable. A failed slot shows a short error marker; it does not block later lines.
- Context for line N uses the most recent completed source→translation pairs with `seq < N`. Pending predecessors are omitted; this is the deliberate quality/latency trade-off that allows parallel requests.
- `TranslationCache` stores accepted results with `store`, not only when the line is current. The cache is cleared on any settings change, so a result from an old session cannot leak into a new one.
- Provider retries remain bounded per request. Concurrency never exceeds `max_in_flight`; if rate limits appear, the user can lower it.

Alternative considered: sequential translation with a queue. Simpler, but a burst of two or three lines adds a full provider latency per line and guarantees lag; the user explicitly asked for parallel requests.

Alternative considered: batch multiple lines into one request. Better context and fewer round trips, but it changes the prompt contract and delays every line until the whole batch is translated. Deferred.

### 5. New-line detection

Replace the single `similarity >= 0.85` gate with a length-aware rule:

- If the new text is longer than the current line and shares a substantial prefix/overlap, treat it as growth even when OCR noise changes part of the prefix.
- If the new text is the same length or shorter, compute the edit distance. For short lines (under about 10 characters), require exact equality or at most one edit to call it jitter; two or more edits are a new line. For longer lines, allow a small proportional difference (the existing `similarity` setting remains the upper guard).
- Never return early on a jitter decision without updating the slot's candidate text when the text is longer or ends with sentence punctuation. The old bug where `current.text` stayed frozen on a partial line must not survive.
- A suppressed jitter does not create a new line or a provider request.

Alternative considered: OCR bounding boxes and line geometry. More reliable for one-character differences, but the OCR outcome currently exposes only merged text. Deferred until the text rule proves insufficient.

### 6. Overlay API and rendering

`OverlayHandle::show` becomes:

```rust
fn show(&mut self, panel: &PanelContent) -> Result<(), OverlayError>;
```

`PanelContent` contains ordered entries from oldest to newest:

```text
PanelEntry {
    text: String,
    kind: Current | Previous | Pending,
    placeholder: bool,
}
```

The overlay maps entries to the fixed slots bottom-up: the newest entry is the bottom slot, older entries fill upward, missing entries stay empty. The renderer:

- Lays out each entry in a fixed slot (`available_width = panel_width - 2*padding`, `slot_lines` maximum) with `cosmic-text`.
- Uses per-span `Attrs::color` so previous entries use `previous_alpha` and pending source text uses a lower alpha. The existing glyph-draw callback already reads the per-glyph color, so no separate alpha pass is needed.
- Shrinks or ellipsizes an entry that exceeds `slot_lines`; it never changes the panel height.
- Draws one panel background and reuses a fixed-size pixel buffer. The panel pixmap is allocated once per style/output; a redraw only blends text into a cleared buffer.
- Keeps the surface configured at the fixed size; `hide` attaches a fully transparent buffer of that size instead of moving the surface to 1x1 at the origin.

`LayerShellHandle::show` becomes a content update plus a draw; the setup path creates the surface and computes placement once.

Alternative considered: one `cosmic-text` buffer for all entries with newline separators. It saves allocations but makes per-slot clipping, bottom alignment, and per-entry alpha harder. Rendering each entry into a fixed slot is simpler and matches the fixed geometry.

### 7. Pipeline state machine and actions

The public `PipelineState` stays `Idle/Watching/Settling/Translating/Showing/Paused/Error`, but the internal data changes:

- `current: Option<CurrentText>` becomes `lines: VecDeque<Line>`, `visible: VecDeque<seq>`, `display_queue: VecDeque<seq>`, `pending_requests: HashMap<(seq, revision), RequestState>`.
- `PipelineAction::Show(String)` becomes `ShowPanel(PanelContent)`; add `CancelTranslation { seq, revision }` and keep `CancelAllTranslations` for pause/shutdown. A single `Hide` remains for pause, capture loss, shutdown.
- `generation` remains the session/config epoch. `seq` and `revision` identify lines and requests. Late results are matched against the line table, not only against the global generation.
- Settling stays per line: a new line starts its settle timer; growth restarts it. `NoText` does not clear the line table or the display queue; it marks the source absent and starts the history linger timer.
- The runtime's `apply_actions` passes `ShowPanel` to the overlay; the overlay render happens on the overlay thread.

The existing `Diagnostics` gains:

- `lines_recognized`, `lines_translated`, `lines_displayed`;
- `display_queue_depth`, `display_wait_ms`, `display_drops`;
- `translation_in_flight`, `translation_queued`;
- `requests_late`, `requests_cancelled`.

### 8. Configuration and settings UI

Add to the config schema (version stays 1; missing fields use defaults):

```toml
[dialogue]
advance_mode = "auto"       # auto | manual
min_visible_ms = 1000       # auto mode only
max_pending_lines = 12

[overlay]
history_slots = 2           # previous lines above current; total slots = 3
slot_lines = 2              # max lines per slot
previous_alpha = 0.5
placeholder = "source"      # source | dots | none
# max_lines is deprecated and ignored; slot_lines replaces it

[translation]
max_in_flight = 3           # 1..=5
```

Validation ranges: `min_visible_ms` 0..=10_000, `max_pending_lines` 1..=64, `history_slots` 0..=4, `slot_lines` 1..=4, `previous_alpha` 0..=1, `max_in_flight` 1..=5.

The settings window gains an **Advance mode** control with a one-line explanation, plus the panel and pacing fields. Changes to `advance_mode`, `min_visible_ms`, and `max_in_flight` apply to subsequent lines; changes to panel shape recreate the overlay once. The tray status remains derived from the pipeline state; a new status label for "waiting for translation" is optional and out of scope.

### 9. Migration and rollback

The application is pre-release and has no persistent user data beyond config. New fields are additive and defaulted, so an existing `config.toml` loads unchanged. `max_lines` is ignored with a warning. The internal overlay trait and action names change, but there is one production backend and one demo; tests are updated with it.

Rollback is a code revert. The old binary ignores unknown config fields (serde does not deny unknown fields), so a config written by the new version still starts under the old version with defaults for the new settings.

## Risks / Trade-offs

- **Auto mode lags when the game outpaces translation** → parallel requests, bounded queue, minimum visible time, diagnostics. The panel shows placeholders rather than losing lines. If the queue overflows, the overflow is reported and the oldest unseen line is dropped, never silently.
- **More concurrent requests can hit provider rate limits** → default concurrency is 3, configurable down to 1, per-request retries remain bounded, and the scheduler releases a slot on failure.
- **Fixed panel covers more game content than a text-sized strip** → panel width and slot count are configurable; `max_width_px` remains the width cap; placement uses the fixed height and can choose the other side.
- **Long translations may exceed a fixed slot** → `slot_lines` is configurable; overflow shrinks or ellipsizes within the slot instead of resizing the panel.
- **Out-of-order translations show a later slot before an earlier one** → slots are pre-allocated and ordered; a placeholder marks the missing earlier line. Strictly holding later fills would add latency without improving order.
- **Parallel requests reduce context quality** → context uses the latest completed pairs; the existing game notes remain the main terminology lever. A source-only context block can be added later if quality tests demand it.
- **Manual mode is a user choice, not detected** → the setting is explicit and switchable while running; the default `auto` is safe for both because a manual game simply produces no new source lines.
- **Existing appearance config semantics change** → new defaults apply; `max_lines` is deprecated with a warning; the settings UI exposes the new shape.

## Open Questions

- The best defaults for `min_visible_ms`, `history_slots`, and `max_in_flight` need live measurement on the target KDE machine; the values above are initial budgets, not measured results.
- Whether a source-only context block for pending predecessors improves translation quality enough to justify a prompt/cache change; defer until the parallel pipeline is measured.
- Whether role transitions need a short fade or slide animation after the fixed geometry lands; not required to meet the continuity contract.
