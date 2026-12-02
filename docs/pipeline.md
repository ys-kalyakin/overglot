# Pipeline

The automatic loop is a pure state machine in
`crates/overglot-app/src/pipeline/state.rs`. It consumes capture frames, OCR
results, translation results, ticks, and user events, and emits actions for the
runtime to execute. Keeping it pure makes timing, queueing, and supersession
deterministic in tests.

## States

```text
Idle -> Watching -> Settling -> Translating -> Showing
          ^             |             |            |
          |             |             |            v
          +-------------+-------------+--------- Watching / Paused / Error
```

| State | Meaning |
|---|---|
| `Idle` | Not started or shut down. |
| `Watching` | Capture is active; waiting for a changed frame. |
| `Settling` | At least one recognized line is waiting for its settle timer. |
| `Translating` | At least one request is in flight or queued for a free slot. |
| `Showing` | The dialogue panel has visible lines. |
| `Paused` | Sampling/OCR/translation stopped, panel hidden, cache preserved. |
| `Error { stage, message }` | OCR or capture failed; later frames recover. |

Translation failures are shown in the affected slot and do not stop later
lines, so they do not enter the global `Error` state.

Actions:

- `RunOcr { frame, generation }`
- `Translate { request, key, tag }` where `tag` is
  `{ generation, seq, revision }`
- `CancelTranslation { seq, revision }`
- `CancelAllTranslations`
- `ShowPanel(PanelContent)`
- `Hide`
- `DestroyOverlay`
- `Status(StatusEvent)`

The runtime runs OCR on a blocking worker, submits translation requests to the
concurrent pool, cancels a single line or the whole pool, and forwards results
with their tag. A request older than six seconds is abandoned by the watchdog:
its slot is freed, the affected line fails, and queued lines continue. Late
results for an abandoned tag are ignored.

## Line table

Each recognized line is a `Line` keyed by `seq` (recognition order) and
`revision` (bumped on typewriter growth). A line carries its source text,
optional translation or error, pending/ready/failed state, settle deadline,
first-seen and ready timestamps, whether it is confirmed, whether it has ever
entered the visible history (`displayed`), and whether it is currently visible.
A new line is provisional until its settle deadline expires.

A line is marked `displayed` exactly when it is pushed into the visible history.
The marker survives source growth, makes `enqueue_display` reject a second
entry, and makes queue draining skip an already displayed sequence. Removing a
line purges its visible and queued entries as well as its line-table row, so a
removed line cannot leave a ghost slot that blocks capacity.

The session `generation` changes only on pause, resume, region change, settings
change, source end, and shutdown. A new line or a different current line does
not bump it. Late results are matched against `seq`/`revision`, not against the
global generation alone.

Before the line-level actions below, the pipeline applies the active profile's
custom OCR filters. `pipeline.filter_patterns` is a list of Rust regular
expressions (up to 64, each up to 512 characters); the global `[pipeline]` value
is only the default for new profiles. The text is trimmed, every expression is
matched against the original text, and the union of all non-empty matches is
removed. Remaining whitespace is collapsed. The order of expressions does not
change the result. If the filtered text is empty, the recognition is treated as
absent source: it creates no line or slot, requests no translation, reports the
skip reason `filtered`, and starts the normal history linger. Expressions that
do not compile are skipped with a warning, so the remaining expressions keep
working. Matching is case-sensitive unless the expression uses `(?i)`.

Removed fragments are logged at debug level as
`custom OCR filter removed a fragment` with the pattern and matched text. The
diagnostics counters are `filter_fragments_removed` (removed fragments) and
`filtered_text_ignored` (recognitions emptied by the filters).

Actions on OCR text:

1. **Minimum length**: text shorter than `pipeline.min_text_chars` (default 15,
   0 disables) is treated as absent source. It does not create or update a
   line, request a translation, or reserve a slot, and it starts the normal
   history linger. `short_text_ignored` records the decision.
2. **Same phrase**: exact text refreshes the line. A variant with the same
   alphanumeric content but different punctuation or word spacing is also the
   same line. One short all-uppercase digit-free token (at most four
   characters) at the start or end is stripped when the remaining content
   matches and has at least eight alphanumeric characters; a trailing token is
   stripped only when the previous source ends with sentence punctuation. The
   line keeps its revision, request, and slot, and its source becomes the text
   without the stripped token. `phrase_variants_suppressed` and the `phrase`
   skip reason record the decision. Digits, case, and larger differences are
   not phrase identity.
3. **Growth**: a longer text that shares at least half of the previous prefix
   is a typewriter continuation, even when OCR noise changes a prefix
   character. Update the source in place, bump the revision, cancel only that
   line's obsolete request, and restart the settle timer. The translated text
   is replaced by the placeholder until the new revision is ready.
4. **Jitter**: a same-length or shorter text within one edit for short lines
   (under 10 characters) or above `similarity` for longer lines is OCR noise.
   It is not retranslated. If it introduces sentence punctuation, the new text
   is kept as the completed source so the finished line is translated once.
5. **Truncation**: a normalized text that is a strict prefix of the newest
   source is a dropped suffix, not a new subtitle. The longer source is kept,
   the line is refreshed, and `truncated_variants_suppressed` records the
   decision. A different shorter line still becomes a new subtitle candidate.
6. **Recent duplicate**: an exact match with an older active line is an OCR
   duplicate when every line recognized after that match is still provisional.
   The provisional successors are discarded, the matched line is refreshed, and
   no new slot or translation request is allocated. If a confirmed line exists
   after the match, the repeat is a new occurrence.
7. **New line**: discard any trailing provisional line, then allocate the next
   `seq` with revision 1, state `Pending`, `confirmed = false`, and a settle
   deadline.

## Duplicate rows

Two layers keep duplicate text out of a row.

1. **Source-level suppression** happens before a line is allocated. Exact
   repeats, same-phrase variants, growth, jitter, truncated suffixes, and
   recent duplicates are handled in the OCR-text path described above.
2. **Within-response collapse** runs on each finished or partial translation.
   The text is split into rendered physical lines, and adjacent lines with the
   same whitespace-insensitive identity are dropped, so `A\nA` renders one line
   and spacing variants such as `-Нет` / `- Нет` count as the same line. This
   applies inside one response only. Distinct lines and their original spacing
   are preserved, and different source lines keep separate rows even when their
   translations are identical.

## Multi-line subtitles

A recognition that contains more than one physical line is one pipeline line,
not several. OCR separates the physical lines with `\n`; the pipeline keeps
that source for translation and display while identity and similarity checks
run on a flattened copy where the line breaks become spaces. The line has one
settle deadline, one revision sequence, one translation request, one cache key,
one display slot, and one history row. The overlay renders the preserved line
breaks inside that slot. Previous entries stop at `overlay.slot_lines`; the
newest entry wraps fully and grows the panel within output space.

The finished translation is also split into physical lines. Adjacent lines with
the same whitespace-insensitive identity are collapsed within the response.
Distinct lines and their original spacing are preserved, so a two-line source
may legitimately translate to one line or to a shorter block.

A two-line block can also arrive as two separate OCR passes. While the newest
line is less than 1500 ms old, the pipeline merges a later pass when it is the
missing physical line: a longer block that ends with the current source, or a
lowercase/dash/ellipsis continuation of a sentence that is still open. The
merge updates the source, bumps the revision, cancels only that line's obsolete
request, and reuses its slot. A recognition that does not fit the current line
stays a new subtitle candidate; the extra checks are in
`multiline_blocks`, `line_fragments_merged`, and `line_fragments_unmatched`.

## Provisional lines

A new line does not join the dialogue history immediately. It is provisional
until its settle deadline expires. If OCR reports `NoText` or a different text
before that happens, the provisional line is discarded without translation or
display. `lines_recognized` counts confirmed lines only, and
`transient_lines_dropped` counts discarded provisional lines.

A line that was already confirmed stays confirmed if it grows later. Its
pending placeholder remains subject to the normal history and linger rules even
if the source then disappears.

## Settling

- A provisional line is confirmed when its settle deadline expires. This is when
  it is counted, enqueued for display, and sent for translation.
- The active profile's `text_reveal` mode selects the effective waits.
  `typewriter` uses the configured `pipeline.settle_ms` (default 500 ms) and
  `pipeline.growth_settle_ms` (default 1000 ms). `instant` uses 0 for both.
- A value of 0 puts the deadline at `now`; the next tick confirms the line
  without a settle wait.
- Growth in a typewriter profile waits `growth_settle_ms` unless it ends with
  sentence punctuation, in which case the normal settle time is used. A value
  of 0 disables the growth wait.
- The behavior card selects the mode per profile. The advanced timing controls
  remain the global tuning for typewriter profiles.
- Multiple lines can be settling at once if the tick loop was delayed; each
  line carries its own deadline.
- Prefix updates never issue translations.

## Reserved slots and the display queue

A line becomes *stable* when its settle timer expires. A stable line is
enqueued for display immediately, even before its translation exists.

- The visible history is the newest `history_slots + 1` lines.
- The newest visible line is the current slot; older visible lines fill previous
  slots above it.
- A line that entered the visible history is marked `displayed` and owns one
  slot. A queue drain, duplicate refresh, or growth update cannot add a second
  slot for it.
- A pending line stays in its slot with the configured placeholder. Linger
  expiry does not clear it; the translation or the failure marker replaces the
  placeholder in the same slot.
- A line already in the visible history keeps its position when its
  translation arrives; the translation fills the same slot.
- Removing an evicted or dropped line also removes its visible slot, so the
  history capacity is freed for later queue draining.
- When the visible history is full, the oldest visible line can be evicted only
  when it is ready (or failed). A pending oldest line blocks the queue, so a
  line is never silently skipped.
- In auto mode the oldest line can be evicted only after its translation has
  been visible for `min_visible_ms`. Manual mode has no timed minimum.
- In auto mode a ready current translation also keeps the current slot until
  `min_visible_ms` has elapsed, even while the visible history has free
  capacity. A pending current line holds the current slot until its translation
  arrives; queued lines wait instead of demoting it. The clock starts at
  `max(visible_since, ready_since)`, so a translation that was ready while
  still queued gets its full visible time after it enters the history.
- Lines that cannot enter the visible history yet wait in a FIFO display queue
  in recognition order. Ticks drain the queue as soon as eviction becomes
  possible, with or without a new OCR result.
- `max_pending_lines` bounds the display queue. On overflow the pipeline
  reports an error, drops the oldest line that has not been displayed yet,
  cancels its request, and increments `display_drops`.

Out-of-order translations are expected: each result fills its own reserved
slot, while earlier pending slots keep their placeholders.

## Streaming partial translations

When the provider streams, deltas are delivered as separate pipeline events.
The pipeline looks up the line by `{generation, seq, revision}` and ignores a
delta when that revision is no longer pending.

- Partial text is stored separately from the final translation and rendered as a
  provisional pending entry. It uses the pending dim factor even when the
  placeholder mode is `none`.
- A partial is split into rendered lines. Adjacent duplicate lines inside that
  partial are collapsed. If every line is dropped, the partial is withheld and
  the slot keeps its placeholder; otherwise the remaining lines are rendered. A
  later partial that diverges is rendered normally. This is a presentation check
  only: it does not mark the line ready or change the ready or
  minimum-visible-time checks. The final result still goes through
  within-response collapse.
- Panel refresh is throttled to roughly 50 ms per line; the final result always
  refreshes immediately.
- Partial text never enters dialogue context or either cache tier and does not
  satisfy ready or minimum-visible-time checks.
- The final cleaned translation replaces the partial, clears it, marks the line
  ready, and enters it into context and cache.
- A mid-stream failure keeps the last partial visible, marks the line failed,
  and increments `translation_stream_failures`; it is never marked ready.
- A delta for an obsolete revision is discarded, and the new revision is
  translated normally.

Diagnostics expose `translation_ttft_ms`, `translation_partial_updates`, and
`translation_stream_failures` alongside `last_translation_ms`.

## Advance modes

`dialogue.advance_mode` is read from config and never inferred from OCR timing.

**Manual**

- The game waits for input; the panel advances when the source changes.
- No minimum visible time is enforced.
- A pending placeholder may stay indefinitely.
- If the player advances faster than translation, the display queue preserves
  order and the panel lags.

**Auto**

- The game advances on its own.
- A filled translation remains visible for at least `min_visible_ms` before it
  can leave the history.
- Lines queue when translation is slower than recognition; the panel may lag
  but does not lose lines on the normal path.

Changing the mode applies to subsequent lines and survives restart (it is
stored in the config).

## Translation scheduling

- A stable pending line requests translation from the cache first: the hot
  layer, then the persistent redb store, then the provider. A store hit is
  promoted back into the hot layer.
- Up to `translation.max_in_flight` requests run concurrently. A streamed
  request occupies one slot until its stream finishes or fails.
- Lines beyond the limit wait in the scheduler queue in recognition order and
  start as slots free up.
- Context for line N contains the most recent completed source→translation
  pairs with `seq < N`; pending predecessors are omitted. Completed pairs stay
  in the bounded context history even after their line leaves the visible
  panel. This is the quality trade-off that allows parallel requests.
- A result is accepted only when its tag matches a request that is still
  outstanding and its line still exists with the same revision.
- A new line does not cancel an older request. Growth of the same line cancels
  only that line's obsolete revision.
- Pause, shutdown, settings reset, and region change cancel the whole pool and
  clear the display queue.
- Accepted results are cached in both tiers when they arrive, even if the line
  has already left the current slot. Results from a stale session generation
  are counted as late and are not cached.
- On failure, that line shows a short error marker and later lines continue.

## Stale display and linger

- Recognizing a new line keeps the previous translations visible; nothing is
  hidden at recognition time. The new line stays provisional until confirmed.
- `NoText` discards provisional lines, stops the source, and keeps the confirmed
  line table and display queue. The panel lingers for `linger_ms` (default
  2500 ms).
- Linger expiry does not hide a panel that still has pending lines. A late
  translation is displayed in its slot; a fresh linger then runs before the
  panel hides.
- `linger_ms = 0` hides immediately when no pending line remains.
- A failed line is treated as ready for eviction; it never blocks the panel
  forever.

## Pause, resume, and lifecycle

- `Pause` increments the generation, cancels all requests, clears the line
  table and display queue, hides the overlay, and preserves the translation
  cache, including its persistent store. Frames received while paused are
  counted as `frames_skipped_paused`.
- `Resume` resets the frame gate and starts `Watching`. A repeated line is
  served from the cache, so the panel can reappear without a provider request.
- `SourceEnded` cancels, clears, hides, and enters `Error { stage: Capture }`.
- `RegionChanged` increments the generation, cancels, clears, resets the gate,
  and watches the new region.
- `SettingsChanged` updates the config and prompt and performs the same reset.
  The translation cache is not cleared: context components are part of its
  key, so old entries become unreachable for the new context but remain
  available if the context returns. The persistent store's LRU bounds prune
  old entries. A profile switch uses this path.
- `Shutdown` flushes the persistent cache, cancels, clears, hides, and emits
  `DestroyOverlay`; the runtime destroys the layer surface and joins its
  thread.

## Recovery and diagnostics

OCR errors enter `Error { stage, message }`, emit `StatusEvent::Error`, and do
not exit. Later frames recover. Translation errors are reported per line and do
not block others.

`Pipeline::diagnostics()` exposes:

- `frames_seen`, `frames_skipped_unchanged`, `frames_skipped_paused`,
  `frames_skipped_idle`;
- `ocr_runs`, `ocr_dispatched`, `ocr_errors`, `last_ocr_ms`,
  `ocr_skipped_stable`, `ocr_skipped_no_text`, `ocr_deferred_busy`,
  `ocr_mode`, `ocr_intervals_ms`, `average_ocr_interval_ms`,
  `ocr_interval_p95_ms`;
- `translation_requests`, `translation_errors`, `last_translation_ms`;
- `cache_hits`, `disk_cache_hits`, `fuzzy_cache_hits`, `fuzzy_cache_misses`,
  `last_fuzzy_similarity`, `late_results`, `no_text`,
  `context_echo_dropped`;
- `lines_recognized`, `transient_lines_dropped`, `duplicate_lines_suppressed`,
  `short_text_ignored`, `truncated_variants_suppressed`,
  `phrase_variants_suppressed`,
  `filter_fragments_removed`, `filtered_text_ignored`, `lines_translated`,
  `lines_displayed`, `multiline_blocks`, `line_fragments_merged`,
  `line_fragments_unmatched`;
- `display_queue_depth`, `display_wait_ms`, `display_drops`;
- `translation_in_flight`, `translation_queued`, `requests_cancelled`;
- `last_skip_reason` (`paused`, `unchanged`, `ocr-busy`, `no-text-backoff`,
  `provisional`, `duplicate`, `short`, `truncated`, `phrase`, `filtered`,
  `idle-lock`);
- `idle_lock_enters`, `idle_lock_exits`, `idle_time_ms`, `idle_lock_active`,
  `cadence_transitions`, `fast_bursts`.

## Adaptive OCR

Adaptive OCR is enabled per game profile and on by default; an explicit
`static_content_idle = false` keeps the old fixed-cadence behavior and is the
high-CPU choice. Entry is text-driven: when recognized text stays similar
across `idle_passes` consecutive OCR passes (similarity ≥
`idle_text_similarity`), the pipeline enters a stable-text lock. OCR dispatch
stops and no new translation requests are made, while the tick machinery keeps
running: settling, display, linger, and in-flight translations complete normally.
The overlay keeps its last state — the lock is not a pause.

Change detection is focused on the subtitle band. The band is the union of the
last recognized block rectangles plus one line-height of margin (at least
24 px), clamped to the frame. The whole region is compared when there are no
blocks or the region is at most four line heights tall. Motion outside the band
does not dispatch OCR.

A changed frame dispatches immediately. At most one OCR run is in flight, and a
completion never starts a back-to-back pass. If OCR was busy when a change
arrived, the next captured frame supplies fresh pixels; the old frame is not
queued. After a no-text result, changed frames may probe at most once per
second, and a static scene probes nothing. The last band is kept for one
immediate retry when a new line appears in it. A text result clears the
backoff.

Release requires a band change, a quiet band, and the minimum idle time
(`idle_min_ms`) before the lock opens and the current frame is dispatched. This
prevents a partially revealed line from unlocking on every intermediate frame.
Scores between `idle_enter_threshold` and `idle_unlock_threshold` hold the
current state, so borderline noise cannot cycle the lock.

The idle/deep intervals (`idle_sample_ms`, `idle_deep_sample_ms`) are OCR probe
intervals, not capture intervals. Capture forwarding keeps the configured fps
and observes every frame; a real change after deep stillness starts a
fast-detection burst of `idle_burst_samples` probes at the active interval.

Manual pause overrides the lock: pause hides the overlay as usual, and both
pause and resume, region changes, settings changes, source end, and shutdown
clear the lock, the band, and the pass streak. Pause/resume, profile switches,
and settings changes also reset the ladder.

## Tests

`crates/overglot-app/tests/pipeline.rs` covers:

- watching → settling → translating → showing;
- instant and noisy typewriter settle timing;
- transient provisional lines discarded on `NoText` or replacement;
- minimum recognized-text filtering, threshold 0, growth reaching the
  threshold, and existing lines protected from short fragments;
- custom filter fragment removal, order-independent unions, empty results,
  invalid expressions, live filter changes, Japanese text, and the new
  diagnostics counters;
- typewriter growth before confirmation;
- short-but-different lines vs OCR jitter vs growth;
- truncated OCR suffix suppression and repeated truncated variants;
- phrase identity for punctuation-only and short uppercase prefix/suffix
  variants, including source stripping and the `phrase` counter; digit changes,
  genuine growth, interior changes, and short cores with an affix are not
  suppressed;
- flicker `A → B(provisional) → A` suppression and repeats after a confirmed
  line;
- within-response collapse: `A\nA` suppression, spacing variants, mixed
  repeated/new blocks, distinct multi-line preservation, streamed duplicate
  lines, and deduplicated pending source placeholders;
- completed rows with identical translations staying separate while dots
  placeholders keep their reserved slots;
- reserved placeholders and same-slot translation fills;
- pending lines blocking eviction and preserving order;
- out-of-order results and per-line cancellation;
- auto minimum visible time, manual immediate advance, queue drain;
- queue overflow drops and diagnostics;
- linger, late translations after the source cleared, zero linger;
- pause/resume, cache reuse across pause, settings changes, key-preserving
  settings changes, and a disk-backed hit after reopening the pipeline;
- OCR failure recovery, translation failure slots, source end, region change,
  shutdown, and the new diagnostics counters;
- static-content idle lock: entry after similar passes, animated frames still
  locking, disabled mode, release after the minimum idle time (latched and
  same-frame), pause and region-change overrides, settings-change toggle,
  and the adaptive sampling ladder with its fast-detection burst.

Frame gating has its own tests in `tests/frame_gate.rs`. Concurrent scheduling
at the service level is covered by `translation_service` unit tests.

## In-place mode

When the active profile selects `overlay.mode = "in_place"`, the pipeline leaves
the panel line state machine and translates recognized OCR blocks directly. Each
block is one translation unit; unchanged text and overlapping geometry reuse the
existing translation, moved blocks keep it and update their rectangle, and
disappearing blocks cancel or discard their request. Requests are queued in
reading order and bounded by the configured in-flight limit.

In-place mode has no display slots, pending placeholders, or translation
history. Only blocks with a ready translation are emitted; blocks
that are pending or failed leave the original game text visible. Recognized
lines that stack with a small vertical gap and overlapping horizontal extents
are grouped before translation: the combined source text is translated once and
drawn as one card covering the union of the source rectangles. In-place requests
use game notes and the configured style, but no previous-line context, because
menu labels are not a dialogue sequence. Each rendered card stays for at least
`pipeline.min_visible_ms` (1 second by default); a newer dialogue waits its turn
instead of replacing a card that just appeared. A single-card dialogue keeps the
largest footprint seen during the chain: if the next line appears within the
visible minimum, its card does not shrink. After a longer pause the next line
starts from its own box. A missing OCR frame keeps the cards
for 500 ms, so a single failed detection does not blink the overlay. The
previous single-card phrase starts from its last on-screen rectangle, slides
into the slot directly above the current card over about 240 ms with an
ease-out curve, and fades to `overlay.style.previous_alpha` on the way. It then
rests there until `pipeline.linger_ms` expires (2.5 seconds by default). If the
next line becomes ready mid-slide, it waits for the running transition to
finish, so two previous phrases never animate at once. `pipeline.linger_ms`
and `overlay.style.previous_alpha` keep their existing meaning.

A dense grid of at least four short labels in two or more rows is treated as a
game menu, not dialogue. Menus are ignored: no item is translated or drawn, and
an existing card is hidden. In-place cards resume when dialogue returns.

## Profile switches

Selecting a game profile is a configuration reset. The runtime applies the new
region, source and target languages, game information, and advance mode, bumps
the session generation, cancels in-flight translation requests, clears the line
table, display queue, and conversational context, resets the frame gate, and
hides the overlay. Results tagged with the previous generation are discarded
and are not displayed or cached.

The translation cache is not cleared. Its keys already include the provider,
model, target language, game information, and prompt context, so entries for
the previous profile remain available and a switch back can reuse them.
