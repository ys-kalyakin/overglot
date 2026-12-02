# auto-translation-pipeline Specification

## Purpose

Runs the automatic capture-to-overlay loop without user input and decides when subtitle text is new, settled, duplicate, stale, or absent.

## Requirements

### Requirement: Automatic operation
When a valid configuration and capture permission exist, the system SHALL start the translation loop automatically without requiring a hotkey or a manual start action. Manual pause and resume SHALL remain available.

#### Scenario: Launch with saved configuration
- **WHEN** the application starts with a saved region, provider credential, and a usable capture session
- **THEN** capture, OCR, and translation begin automatically and translations appear without further user action

#### Scenario: Incomplete configuration
- **WHEN** the region or provider credential is missing
- **THEN** the pipeline does not run translations and the settings UI shows what is needed

### Requirement: Changed-frame gating
The pipeline SHALL run OCR only when the captured region differs from the last frame submitted to OCR, using a pixel tolerance that ignores compression and dithering noise but detects glyph changes.

#### Scenario: Static subtitle
- **WHEN** the region is unchanged between samples
- **THEN** no OCR run occurs

#### Scenario: New subtitle
- **WHEN** a subtitle appears or changes
- **THEN** the changed frame is submitted to OCR

#### Scenario: Sub-threshold noise
- **WHEN** only dithering, video noise, or a blinking cursor within tolerance changes
- **THEN** the frame is treated as unchanged and OCR is skipped

### Requirement: Settling and typewriter handling
Before translating new text, the pipeline SHALL wait until the text has been stable for the effective settle time. The active profile's text reveal mode SHALL select the effective values: `instant` uses zero for both waits, and `typewriter` uses the configured settle time (default 0.5 seconds) and growth time. A zero wait SHALL confirm the line on the next pipeline tick. A growing typewriter line SHALL wait until the sentence ends or the growth time passes.

#### Scenario: Instant subtitle
- **WHEN** a typewriter profile uses the default settle time and a complete subtitle appears at once
- **THEN** it is translated after it has been stable for the settle time

#### Scenario: Instant text with settle disabled
- **WHEN** the effective settle time is 0 and a complete subtitle appears at once
- **THEN** the line is confirmed on the next pipeline tick and translation starts without a settle wait

#### Scenario: Instant profile
- **WHEN** the active profile's mode is `instant` and a complete subtitle appears at once
- **THEN** the line is confirmed on the next pipeline tick without a settle wait

#### Scenario: Instant profile growth
- **WHEN** the active profile's mode is `instant` and a recognized line grows
- **THEN** the updated line is confirmed on the next tick and translated without a growth wait

#### Scenario: Typewriter profile waits
- **WHEN** the active profile's mode is `typewriter` and a line grows before the sentence ends
- **THEN** the effective growth wait is the global growth time

#### Scenario: Missing mode
- **WHEN** the active profile has no text reveal mode
- **THEN** the effective settle and growth waits are the global configured values

#### Scenario: Typewriter reveal
- **WHEN** the text changes from a partial line to a longer version of the same line
- **THEN** the pipeline waits and translates the completed line once instead of translating each prefix

#### Scenario: Mid-sentence pause
- **WHEN** typing pauses on a comma or ellipsis without ending the sentence
- **THEN** the pipeline waits the growth settle time before translating

#### Scenario: Growth wait disabled
- **WHEN** the effective growth wait is 0 and a line grows
- **THEN** the line is confirmed on the next tick without an additional growth wait

#### Scenario: Profile switch changes timing
- **WHEN** the active profile changes from `instant` to `typewriter` or back
- **THEN** subsequent lines use the new effective waits without restarting the application

### Requirement: Duplicate suppression
The pipeline SHALL treat a different text as OCR jitter only when the difference is limited to a small number of characters relative to the line length and the text is not longer than the current line. It SHALL treat a longer text that preserves most of the current line as growth, even when OCR noise changes part of the prefix. A suppressed update SHALL NOT freeze the slot's source text against later genuine changes.

#### Scenario: Repeated line
- **WHEN** a previously translated subtitle with the same normalized text reappears under the same context
- **THEN** the cached translation is shown without a new request

#### Scenario: Short but different line
- **WHEN** OCR recognizes a short line that differs from the current line by a meaningful character change
- **THEN** it is treated as a new subtitle, receives a new slot, and is translated

#### Scenario: OCR jitter
- **WHEN** OCR output for the same long line differs only by one or two noisy characters and is not longer
- **THEN** it is treated as the same subtitle and is not retranslated

#### Scenario: Genuine change
- **WHEN** the text differs beyond the length-aware jitter tolerance
- **THEN** it is treated as a new subtitle and is translated

#### Scenario: Noisy typewriter growth
- **WHEN** a growing line adds new text but OCR noise changes part of the already recognized prefix
- **THEN** it is treated as growth, the slot's source text is updated, and the completed line is translated once

### Requirement: Stale translation policy
The pipeline SHALL keep the current and previous translations in a dialogue history and SHALL NOT hide the previous translation when new source text is recognized. When a source line is recognized but not yet translated, the pipeline SHALL reserve its slot and keep previous lines visible. When source text disappears, the pipeline SHALL keep the panel for the configured history linger time, but SHALL NOT hide pending lines before their translations are displayed. A visible pending line SHALL keep the panel visible until its translation is displayed or its failure marker replaces the placeholder, and linger expiry SHALL NOT clear it.

#### Scenario: New line replaces old
- **WHEN** a new subtitle is recognized while an older translation is displayed
- **THEN** the older translation moves to a previous slot, the new line's slot is reserved, and the panel remains visible

#### Scenario: Subtitle cleared
- **WHEN** OCR reports no text
- **THEN** the last translations remain visible for the configured history linger time and then disappear if no pending line remains

#### Scenario: Linger disabled
- **WHEN** the history linger time is configured to zero
- **THEN** the panel is hidden as soon as no current or pending line remains

#### Scenario: Late translation after the source cleared
- **WHEN** a translation arrives after its source line has disappeared but before the pending line is dropped
- **THEN** it is displayed in its reserved slot before the panel hides

#### Scenario: Placeholder-only panel is held
- **WHEN** the visible history contains a pending line and OCR reports no text
- **THEN** the panel stays visible with its placeholder after the linger time and the line is not cleared

#### Scenario: Pending line failure resolves the placeholder
- **WHEN** translation fails for a visible pending line
- **THEN** the failure marker replaces the placeholder in the same slot and the panel follows the normal history and linger rules

### Requirement: Pause and resume
Pausing SHALL stop frame sampling, OCR, and translation requests, hide the overlay, and preserve cached translations and context. Resuming SHALL continue without restarting the application.

#### Scenario: Pause
- **WHEN** the user pauses from the tray
- **THEN** no OCR or translation work occurs and the overlay is hidden

#### Scenario: Resume
- **WHEN** the user resumes from the tray
- **THEN** sampling restarts and the next new subtitle is translated normally

### Requirement: Recovery and diagnostics
The pipeline SHALL survive OCR, translation, or overlay errors without exiting, SHALL report the failing stage, and SHALL continue processing later frames. It SHALL expose diagnostics including frame timing, OCR duration, translation duration, time to first streamed token, stream completion duration, partial update count, stream failure count, skip reasons, recognized, translated, and displayed line counts, pending display queue depth, and display drops. It SHALL additionally expose idle-lock enter and exit events, the accumulated time spent in the idle lock, sampling interval transitions, and fast-detection bursts. It SHALL accumulate total time and run counts for OCR, translation, and overlay rendering, and count forwarded frames and frames skipped as unchanged, OCR-busy, or idle-locked, so per-stage averages and frame attribution are available in a release build.

#### Scenario: OCR failure
- **WHEN** a recognition run fails
- **THEN** the error is reported and later frames are still processed

#### Scenario: Translation failure
- **WHEN** a translation request fails
- **THEN** the failure is shown in that line's slot, later lines are still translated and displayed, and the application remains responsive

#### Scenario: Diagnostics
- **WHEN** diagnostics are enabled
- **THEN** each pipeline step records why a frame was skipped or processed, how long each stage took, and how many lines are pending or were dropped

#### Scenario: Streaming diagnostics
- **WHEN** a streamed translation runs
- **THEN** diagnostics record its time to first token, completion duration, partial updates, and any stream failure

#### Scenario: Display backlog
- **WHEN** OCR recognizes lines faster than translations complete
- **THEN** the diagnostics show a growing pending display queue without silently dropping recognized lines

#### Scenario: Idle lock diagnostics
- **WHEN** the pipeline enters or exits the idle lock
- **THEN** diagnostics record the transition and the accumulated time spent in the lock

#### Scenario: Cadence diagnostics
- **WHEN** the sampling interval changes ladder level or a fast-detection burst runs
- **THEN** diagnostics record the interval transition or the burst

#### Scenario: Cumulative stage totals
- **WHEN** OCR, translation, or overlay work completes several times
- **THEN** diagnostics report the accumulated time and count for that stage

#### Scenario: Frame skip attribution
- **WHEN** frames are forwarded, skipped as unchanged, skipped while OCR is busy, or skipped while idle-locked
- **THEN** diagnostics report each count separately

### Requirement: Dialogue advance mode
The system SHALL use an explicitly configured advance mode for every game session, `manual` or `auto`, and SHALL NOT infer or change the mode automatically. Manual mode SHALL NOT auto-scroll the dialogue history or force a minimum display time. Auto mode SHALL advance the history with the recognized source lines, enforce a minimum visible time per translation, and queue lines when translation is slower than recognition.

#### Scenario: Manual game
- **WHEN** the configured mode is `manual` and the source line has not changed
- **THEN** the current translation or its placeholder remains displayed without a forced timeout and the history does not auto-scroll

#### Scenario: Manual advance
- **WHEN** the configured mode is `manual` and a new source line appears after the player advances
- **THEN** the previous line moves to a history slot and the new line takes the current slot

#### Scenario: Auto game
- **WHEN** the configured mode is `auto` and new source lines appear on a fixed cadence
- **THEN** the history follows the source lines, each translation remains visible for at least the configured minimum time, and lines that are not ready wait in a queue

#### Scenario: Mode is explicit
- **WHEN** OCR timing suggests a different pace than the configured mode
- **THEN** the pipeline keeps the configured mode and does not switch automatically

#### Scenario: Mode change
- **WHEN** the user changes the advance mode
- **THEN** the new mode applies to subsequent lines and survives a restart

### Requirement: Reserved source lines and display queue
Every stable recognized source line SHALL receive a display slot at recognition time and SHALL be retained until it has been displayed for the required time or the panel is hidden. Lines that cannot enter the visible history yet SHALL be queued in recognition order. The pending queue SHALL be bounded; on overflow the system SHALL report an overflow and SHALL drop the oldest not-yet-displayed line, recording the drop in diagnostics, rather than dropping lines silently. When a line enters the visible history it SHALL be marked as displayed and SHALL remain the only owner of its slot until eviction, pause, or a session reset. A displayed line SHALL NOT be re-enqueued or re-added by duplicate or growth handling, and removing a line SHALL remove its visible slot as well as its queued entry.

#### Scenario: Translation slower than OCR
- **WHEN** OCR recognizes several lines before their translations complete
- **THEN** the lines are queued in recognition order and each is displayed in turn

#### Scenario: Source disappears before translation
- **WHEN** a line disappears from the capture region before its translation arrives
- **THEN** the line remains in the display queue and its translation is still displayed when it arrives

#### Scenario: Minimum visible time
- **WHEN** a new translation is ready while the current translation has been visible for less than the configured minimum
- **THEN** the new line waits in the queue and the current translation remains visible

#### Scenario: Queue overflow
- **WHEN** the pending display queue reaches its configured bound
- **THEN** the system reports an overflow, drops the oldest not-yet-displayed line, and increments the display-drop diagnostic

#### Scenario: Pause clears the queue
- **WHEN** the user pauses translation
- **THEN** pending display lines are cleared and the panel is hidden

#### Scenario: Evicted line does not return
- **WHEN** a line has left the visible history and a later tick or queue drain runs
- **THEN** the evicted line is not re-enqueued or re-shown, and only the current history remains in the panel

#### Scenario: Displayed line is never duplicated
- **WHEN** a line has already entered the visible history and later panels are built
- **THEN** that line identity appears in only one slot and is not duplicated by a queue drain, duplicate refresh, or growth update

#### Scenario: Pending placeholder resolves in place
- **WHEN** a visible pending line receives its translation
- **THEN** the translation replaces the placeholder in the same slot without removing and re-adding the line

#### Scenario: Removing a line frees its slot
- **WHEN** a visible line is evicted or a queued line is dropped
- **THEN** its identity no longer occupies visible history capacity and cannot block later queue draining

### Requirement: Parallel translation scheduling
The pipeline SHALL issue translation requests for queued lines concurrently up to a configured limit and SHALL tag each request with the line's recognition sequence. It SHALL accept results in any order and assign each result to its line's reserved slot. A request SHALL NOT be cancelled solely because a different line became current; it SHALL be cancelled only when its own source text grows, or on pause, shutdown, or configuration reset.

#### Scenario: OCR outpaces translation
- **WHEN** OCR recognizes a new stable line while previous translation requests are still in flight and the concurrency limit is not reached
- **THEN** the new line's translation starts without waiting for the previous requests to finish

#### Scenario: Out-of-order completion
- **WHEN** a later line's translation completes before an earlier line's translation
- **THEN** each result fills its own reserved slot and the display order remains the recognition order

#### Scenario: Line change does not cancel
- **WHEN** line A is being translated and line B becomes the current source line
- **THEN** line A's request continues, its result is cached, and it is displayed in line A's slot

#### Scenario: Same-line growth cancels
- **WHEN** the source text of a line that is being translated grows
- **THEN** that line's obsolete request is cancelled or disregarded and the completed text is translated once

#### Scenario: Concurrency limit reached
- **WHEN** the configured number of requests is already in flight
- **THEN** additional lines wait in the queue and start as request slots become free

#### Scenario: Pause cancels all requests
- **WHEN** the user pauses translation
- **THEN** all in-flight requests are cancelled and their results are not displayed

### Requirement: Provisional line confirmation
A newly recognized text SHALL remain provisional until the configured settle time expires. When the settle time is 0, the line SHALL be confirmed on the next pipeline tick. If OCR reports no text or a different text before that confirmation, the provisional line SHALL be discarded without translation, display, or allocation of a visible slot. A line that was already confirmed once SHALL remain confirmed if it grows later, and SHALL NOT be discarded merely because the source subsequently becomes empty.

#### Scenario: Transient false positive
- **WHEN** OCR reports a line once and reports no text before the settle time expires
- **THEN** the line is discarded and no translation request is made

#### Scenario: Confirmed subtitle
- **WHEN** recognized text remains the newest text for the full settle time
- **THEN** it is confirmed, receives its display slot, and is translated once

#### Scenario: Zero settle confirmation
- **WHEN** the settle time is 0 and OCR reports a line
- **THEN** the line is confirmed on the next pipeline tick

#### Scenario: Replaced before confirmation
- **WHEN** OCR reports one text and then a different text before the first one settles
- **THEN** the first provisional line is discarded and only the later text can be confirmed

#### Scenario: Typewriter before confirmation
- **WHEN** a provisional line grows into a longer version of itself before confirmation
- **THEN** it remains one provisional line with a refreshed settle deadline and is translated once when complete

#### Scenario: Confirmed line grows then disappears
- **WHEN** a line has already been confirmed and later grows and then OCR reports no text
- **THEN** the confirmed line remains subject to the existing history and linger behavior and is not discarded as provisional

### Requirement: Recent duplicate suppression
When recognized text exactly matches an older active line and every line recognized after that matching line is still provisional, the pipeline SHALL treat the repeat as an OCR duplicate. It SHALL discard the intervening provisional lines, keep the earlier line, and SHALL NOT allocate a new visible slot or translation request. When a confirmed different line exists after the matching line, the repeat SHALL be treated as a new occurrence.

#### Scenario: Flicker between two lines
- **WHEN** a confirmed line A is followed by a provisional line B and then A is recognized again before B is confirmed
- **THEN** B is discarded, A remains the current line, and A is not duplicated in the panel

#### Scenario: Repeated line after a confirmed line
- **WHEN** a line A is followed by a confirmed different line B and then A is recognized again
- **THEN** the repeat is treated as a new subtitle and may receive a new slot

#### Scenario: Repeated current line
- **WHEN** the newest recognized text is identical to the newest active line
- **THEN** the existing line is refreshed without a new slot or translation request

#### Scenario: Different text
- **WHEN** the incoming text matches no active line and is not a growth or jitter variant of the newest line
- **THEN** it becomes a provisional new line as usual

### Requirement: Custom recognized-text filtering
The pipeline SHALL apply the active profile's regular-expression filters to each recognized text block before the minimum-length check, dialogue heuristics, line creation, and translation. It SHALL remove every matched fragment and continue processing the remaining text. Multiple patterns SHALL be evaluated independently against the original text, and the union of their matches SHALL be removed.

#### Scenario: Remove a license plate from dialogue
- **WHEN** the active profile contains a pattern for vehicle plates and OCR returns `GET IN THE CAR LC 5241`
- **THEN** the plate fragment is removed and only `GET IN THE CAR` is translated and displayed

#### Scenario: Multiple patterns match one block
- **WHEN** two configured patterns match two different fragments of the same recognized text
- **THEN** both fragments are removed and the remaining text continues through the pipeline

#### Scenario: No pattern matches
- **WHEN** none of the configured patterns match the recognized text
- **THEN** the text continues through the pipeline unchanged

#### Scenario: Filters run before other checks
- **WHEN** a custom pattern removes a fragment and the remaining text falls below the configured minimum length
- **THEN** the existing short-text behavior applies to the remaining text

#### Scenario: Pattern matches Japanese text
- **WHEN** a configured pattern matches a fragment of recognized Japanese text
- **THEN** the fragment is removed and the remaining Japanese text continues through the pipeline

### Requirement: Empty result after custom filtering
When the configured filters remove all recognized characters, the pipeline SHALL treat the recognition as absent source. It SHALL NOT create or modify a dialogue line, request a translation, or reserve an overlay slot, and it SHALL record the filter skip reason.

#### Scenario: Only a plate is recognized
- **WHEN** OCR returns only a vehicle plate that matches a configured pattern
- **THEN** no line is created, no translation is requested, no overlay slot is reserved, and diagnostics report a filter skip

#### Scenario: Filtered text discards a provisional line
- **WHEN** a provisional line is waiting for settlement and the next recognition is emptied by a custom filter
- **THEN** the provisional line is discarded as if OCR had reported no text

#### Scenario: Filtered text starts history linger
- **WHEN** the source disappears and OCR reports only text emptied by a custom filter
- **THEN** history linger starts as if no text were recognized

### Requirement: Custom filter pattern availability
The pipeline SHALL skip an invalid regular expression and continue with the valid patterns and normal recognition. It SHALL apply a changed filter list to subsequent recognitions without restarting the application.

#### Scenario: Invalid expression in a profile
- **WHEN** the active profile contains a pattern that does not compile
- **THEN** the remaining valid patterns still apply and OCR and translation continue

#### Scenario: Filter list changes while running
- **WHEN** the user edits the active profile's filter list while capture is running
- **THEN** subsequent recognitions use the updated list without restarting the application

#### Scenario: Profile switch changes filters
- **WHEN** the active profile changes to one with a different filter list
- **THEN** subsequent recognitions in the new session use that profile's filters

### Requirement: Filtering diagnostics
The pipeline SHALL expose diagnostics for filtering decisions: the number of provisional lines discarded, the number of duplicate lines suppressed, the number of recognized lines ignored for being shorter than the configured minimum, the number of custom filter matches applied, and the number of recognitions emptied by custom filters. It SHALL expose the most recent discard reason so the behavior can be verified and tuned without changing the OCR region.

#### Scenario: Discarded provisional line
- **WHEN** a provisional line is discarded because OCR reported no text or a different text
- **THEN** the discarded-provisional counter increases and the reason is available in diagnostics

#### Scenario: Suppressed duplicate
- **WHEN** a repeat is suppressed because all later lines are provisional
- **THEN** the duplicate-suppression counter increases and the retained line remains current

#### Scenario: Ignored short text
- **WHEN** recognized text is shorter than the configured minimum
- **THEN** the short-text counter increases and the skip reason reports a short recognition

#### Scenario: Truncated OCR variant
- **WHEN** a shorter OCR variant of the current line is treated as jitter
- **THEN** the jitter decision is observable through the skip reason without allocating a line

#### Scenario: Custom filter removes a fragment
- **WHEN** a configured pattern removes part of the recognized text and some text remains
- **THEN** the custom-filter match counter increases and the remaining text continues through the pipeline

#### Scenario: Custom filter empties the recognition
- **WHEN** the configured patterns remove all recognized characters
- **THEN** the emptied-recognition counter increases and the skip reason reports custom filtering

### Requirement: Minimum recognized text length
The pipeline SHALL ignore recognized source text shorter than the configured minimum character count. The default SHALL be 15 characters and a value of 0 SHALL disable the filter. Ignored text SHALL NOT create or modify a dialogue line and SHALL NOT be translated or displayed. The pipeline SHALL treat an ignored short recognition as absent source for history-linger purposes. In in-place mode this minimum-length check SHALL NOT apply, because that mode translates short menu and HUD labels.

#### Scenario: Short OCR garbage
- **WHEN** OCR reports a fragment shorter than the configured minimum
- **THEN** no line is created, no translation request is made, and no overlay slot is reserved

#### Scenario: Typewriter reaches the threshold
- **WHEN** a growing subtitle is shorter than the minimum and later reaches the configured length
- **THEN** a line is created only from the version that meets the threshold

#### Scenario: Existing line is protected
- **WHEN** a valid line is visible and OCR briefly reports only a shorter fragment of it
- **THEN** the visible line keeps its previous source text and the short fragment does not replace it

#### Scenario: Short text is treated as absence
- **WHEN** the source disappears and OCR reports only short noise
- **THEN** history linger starts as if no text were recognized

#### Scenario: Filter disabled
- **WHEN** the minimum is configured as 0
- **THEN** every non-empty recognized text can start or update a line as before

#### Scenario: Short in-place label
- **WHEN** in-place mode recognizes a short menu or HUD label that passes the active filters and plausibility rules but is shorter than the configured minimum
- **THEN** the label is translated and rendered in place

### Requirement: Adjacent OCR variant suppression
When incoming recognized text is a truncated variant of the newest active line, the pipeline SHALL treat it as OCR jitter even when the removed suffix exceeds the normal short-line edit tolerance. It SHALL keep the longer source text, refresh the line, and SHALL NOT allocate a visible slot or translation request. A shorter text that is not a prefix or near-match of the newest line SHALL remain a candidate for a new subtitle.

#### Scenario: OCR drops the suffix
- **WHEN** the current line is `Это длинная строка` and OCR next reports `Это длинная`
- **THEN** the shorter text is treated as jitter and the line is not duplicated

#### Scenario: OCR drops the suffix twice
- **WHEN** the same truncated source is reported over several frames
- **THEN** the line remains one line, is not retranslated, and no second slot appears

#### Scenario: Different shorter line
- **WHEN** the incoming shorter text does not share the current line's prefix
- **THEN** it is treated as a new subtitle candidate

#### Scenario: Translated duplicate rows
- **WHEN** two adjacent active lines have different source text but their translations render identically
- **THEN** both translated rows are displayed in recognition order, as defined by the subtitle-overlay capability

### Requirement: Streamed partial translation display
While a translation is streaming, the pipeline SHALL display partial translated text in the line's reserved slot without marking the line ready. The final cleaned translation SHALL replace the partial text. Partial text SHALL NOT satisfy the line's ready state, minimum visible time, or cache eligibility. If the stream fails, the line SHALL follow the translation failure policy and SHALL NOT be marked ready.

#### Scenario: Partial text appears
- **WHEN** the first streamed content arrives for a visible pending line
- **THEN** the slot shows the partial text while the line remains pending

#### Scenario: Final text replaces partial
- **WHEN** the stream completes
- **THEN** the cleaned final translation replaces the partial text and the line becomes ready

#### Scenario: Partial does not count as ready
- **WHEN** a slot shows partial text but the stream has not completed
- **THEN** the line does not satisfy minimum-visible-time or queue-advance conditions as a ready translation

#### Scenario: Stream failure keeps the panel stable
- **WHEN** a stream fails after showing partial text
- **THEN** the failure is reported for that line, the line is not marked ready, and other visible lines remain

#### Scenario: Line growth discards partial text
- **WHEN** the source text of a streaming line grows
- **THEN** the partial text for the obsolete revision is discarded and the new revision is translated

#### Scenario: Streaming disabled
- **WHEN** streaming is disabled
- **THEN** the slot keeps its placeholder until the final translation arrives

### Requirement: Profile switch isolation
When the active game profile changes, the pipeline SHALL reset the dialogue session: it SHALL bump the session generation, cancel in-flight translation requests, clear the line table and display queue, reset the frame gate, and hide the overlay. It SHALL then continue with the new profile's region, languages, game information, advance mode, and text reveal mode. It SHALL NOT clear the translation cache, and results from the previous session SHALL NOT be displayed or cached.

#### Scenario: Switch mid-session
- **WHEN** the active profile changes while a line is settling or translating
- **THEN** the current line table and display queue are cleared, in-flight requests are cancelled, the overlay is hidden, and the next frame is processed with the new profile

#### Scenario: Late result from the previous session
- **WHEN** a translation result for the previous profile arrives after the switch
- **THEN** it is discarded and is neither displayed nor cached

#### Scenario: Cache remains available
- **WHEN** the user switches back to a profile and recognizes a line with the same context
- **THEN** the translation cache can satisfy the request without a provider call

#### Scenario: No restart
- **WHEN** the profile switch completes
- **THEN** capture, OCR, translation, and the overlay continue without restarting the application

#### Scenario: Incomplete profile
- **WHEN** the new profile has an unconfirmed region or language pair
- **THEN** the pipeline stays idle and the overlay is hidden until the profile's setup is complete

### Requirement: Overlay rendering does not stall the pipeline

The pipeline SHALL continue capture, OCR, translation, queuing, and status processing while the overlay renders. An accepted overlay update SHALL NOT block the pipeline loop, and a slow or failed render SHALL NOT delay later frames, translations, or overlay updates. Overlay render failures SHALL be reported through the existing pipeline error path.

#### Scenario: Slow overlay render
- **WHEN** an overlay render takes longer than a pipeline tick
- **THEN** capture, OCR, translation, and queue processing continue, and subsequent panels are still delivered

#### Scenario: Overlay render failure
- **WHEN** an overlay render fails
- **THEN** the failure is reported as a pipeline error and later frames and translations are still processed

#### Scenario: New panel during an older render
- **WHEN** the pipeline produces a new panel while an older panel is still rendering
- **THEN** the pipeline submits the new panel without waiting and the newer content can supersede the older render

### Requirement: Overlay update diagnostics

The pipeline diagnostics SHALL include the duration of the most recent overlay render and the number of overlay updates that were coalesced or discarded because a newer panel superseded them.

#### Scenario: Diagnostics after coalescing
- **WHEN** overlay updates are superseded before rendering
- **THEN** the pipeline diagnostics report the number of superseded updates

#### Scenario: Diagnostics after a slow render
- **WHEN** an overlay render completes
- **THEN** the pipeline diagnostics report its duration

### Requirement: Content-stability idle lock entry
When the static-content idle mode is enabled and recognized text stays similar across the configured consecutive OCR passes, the pipeline SHALL enter an idle lock: OCR and translation stop while the overlay keeps the last state.

#### Scenario: Enter idle on stable text
- **WHEN** idle mode is enabled and recognized text stays similar across the configured consecutive OCR passes
- **THEN** OCR and translation work stop and the overlay keeps showing the last state instead of hiding it

#### Scenario: Animated frames still enter idle
- **WHEN** animation or compression noise keeps frames changing enough to rerun OCR while recognized text stays similar across the configured consecutive passes
- **THEN** the idle lock is entered even though changed-frame gating alone never skipped those frames

#### Scenario: Idle mode disabled
- **WHEN** the active profile has the static-content idle mode off
- **THEN** the pipeline keeps sampling and running OCR at the fixed cadence with no idle lock

### Requirement: Idle lock release
The idle lock SHALL release only when region change exceeds the unlock threshold, strictly higher than the enter threshold, after the lock has been held for the minimum idle time. While region change stays between the two thresholds the pipeline SHALL keep its current state without cycling. Manual pause SHALL remain available and override the lock.

#### Scenario: Unlock on real change
- **WHEN** the idle lock is held and the region change exceeds the unlock threshold after the minimum idle time
- **THEN** OCR and translation resume and a new subtitle is recognized and translated as usual

#### Scenario: Minimum idle time holds the lock
- **WHEN** the region change exceeds the unlock threshold while the lock has been held for less than the minimum idle time
- **THEN** the lock is not released until both the unlock threshold and the minimum idle time are satisfied

#### Scenario: Hysteresis between thresholds
- **WHEN** the region change stays between the enter and unlock thresholds
- **THEN** the pipeline keeps its current idle or active state without rapid cycling

#### Scenario: Manual pause overrides idle
- **WHEN** the user pauses while the idle lock is held
- **THEN** the pause behavior applies with the overlay hidden, and on resume the idle lock is cleared and re-entered only when the entry conditions hold again

#### Scenario: Profile switch exits idle
- **WHEN** the active profile changes while the idle lock is held
- **THEN** the idle lock is cleared with the session reset and the pipeline processes the new profile normally

### Requirement: Adaptive sampling cadence
When the static-content idle mode is enabled and frames show no significant change, the pipeline SHALL stretch the sampling interval through the configured active, idle, and deep-idle ladder while the capture session stays up. When change returns after a still period long enough to reach the deep-idle level, it SHALL sample at the active interval for the configured fast-detection burst before stretching again. With idle mode disabled the interval SHALL stay at the active cadence.

#### Scenario: Stretched sampling during stillness
- **WHEN** idle mode is enabled and frames keep showing no significant change
- **THEN** the sampling interval stretches through the idle and deep-idle ladder levels while capture continues

#### Scenario: Fast-detection burst
- **WHEN** change returns after the region has been still long enough to reach the deep-idle level
- **THEN** the pipeline samples at the active interval for the configured burst before stretching the interval again

#### Scenario: Capture session stays up
- **WHEN** the sampling interval stretches or a burst runs
- **THEN** the capture session continues without a restart and only the sampling cadence changes

#### Scenario: New dialogue is not missed
- **WHEN** a new subtitle appears during or right after a fast-detection burst
- **THEN** the changed frame is sampled and processed at the active cadence instead of waiting for a stretched interval

#### Scenario: Fixed cadence when disabled
- **WHEN** the static-content idle mode is disabled
- **THEN** the sampling interval stays at the active cadence

### Requirement: Whitespace-insensitive OCR line identity

When OCR re-reports the same visible characters with different word spacing or a different number of physical lines, the pipeline SHALL treat the variant as the same dialogue line. It SHALL compare the flattened visible characters, ignoring whitespace and line breaks, and SHALL NOT allocate another visible slot or start another translation request for that variant.

#### Scenario: OCR joins or splits words

- **WHEN** OCR first reports `Collectsixhookers...` and then reports `Collectsix hookers...` or `Collect six hookers...`
- **THEN** the pipeline keeps one dialogue line, one slot, and the existing translation request

#### Scenario: Line-break variant

- **WHEN** OCR reports the same visible characters first as one line and then as two physical lines
- **THEN** the pipeline keeps one dialogue line, refreshes its source in place, and does not allocate a second slot or request

#### Scenario: Spacing variant is not a new history occurrence

- **WHEN** a spacing-only or line-break-only variant arrives after the line is already displayed
- **THEN** the line is refreshed in place and does not appear twice in the panel

### Requirement: Multi-line subtitle block is one line
The pipeline SHALL treat a recognized multi-line block as one dialogue line. It SHALL apply one settle deadline, one recognition sequence and revision, one translation request and cache key, one reserved display slot, and one history row per block. Line breaks SHALL NOT create additional lines, slots, or translation requests, and the block SHALL retain its line breaks for rendering.

#### Scenario: Two-line block is one request
- **WHEN** OCR returns a two-line subtitle block
- **THEN** the pipeline sends one translation request containing both lines and reserves one display slot

#### Scenario: Two-line block is one history row
- **WHEN** a two-line block is displayed
- **THEN** the panel contains one entry for the block; its intentional breaks are preserved, and wrapping may add more rendered lines

#### Scenario: Independent lines remain separate
- **WHEN** OCR returns one line in one pass and a different, unrelated line in a later pass
- **THEN** the pipeline may create separate dialogue lines instead of merging them

#### Scenario: Growth of a two-line block
- **WHEN** a recognized two-line block grows or changes within the growth window
- **THEN** the block remains one line with one revised translation request and one slot

### Requirement: Cross-frame fragment coalescing
The pipeline SHALL merge a later recognition that is a prefix, suffix, or adjacent continuation of the current line into that line instead of starting a new subtitle. It SHALL merge only when the fragment is consistent with the current block's visible text and arrives within the growth settle window. A recognition that does not match the current block SHALL remain a new subtitle candidate.

#### Scenario: Top line then bottom line
- **WHEN** OCR first returns the top line of a subtitle and then returns its bottom line within the growth window
- **THEN** the pipeline merges them into one dialogue line in reading order and translates the combined block once

#### Scenario: Bottom line then top line
- **WHEN** the fragment order is reversed across frames
- **THEN** the pipeline still merges them into one dialogue line with top-to-bottom source order

#### Scenario: Independent next subtitle
- **WHEN** the later recognition is an unrelated sentence and not a prefix, suffix, or adjacent continuation
- **THEN** the pipeline starts a new subtitle instead of merging it

#### Scenario: Fragment outside the window
- **WHEN** a matching fragment arrives after the growth settle window has expired
- **THEN** the pipeline does not merge it into the old line and treats it as a new candidate

### Requirement: Multi-line subtitle render contract
The pipeline SHALL pass a block's line breaks to the panel and SHALL render a multi-line block inside one reserved slot. A previous entry SHALL be limited to `overlay.slot_lines`; the newest entry SHALL wrap to its full text and may grow the panel within the output-space budget. Panel height SHALL be derived from rendered text lines, not source line count. Only a block that exceeds the physical output-space budget SHALL be truncated as a whole.

#### Scenario: Two-line block in one slot
- **WHEN** a two-line block with a two-line translation is displayed
- **THEN** the panel shows two text lines in one slot without consuming a second dialogue slot

#### Scenario: Slot limit reached
- **WHEN** the newest multi-line block needs more lines than `overlay.slot_lines`
- **THEN** it renders all wrapped lines and the panel grows, without using a second slot

#### Scenario: Previous block exceeds the line limit
- **WHEN** a previous multi-line block needs more lines than `overlay.slot_lines`
- **THEN** it is truncated with an ellipsis and the panel does not grow for it

#### Scenario: Output limit reached
- **WHEN** the newest block cannot fit in the output space available to the panel
- **THEN** it is truncated with an ellipsis and the panel stays inside the output

#### Scenario: One-line translation of a two-line block
- **WHEN** the translation is a single line but the source had two lines
- **THEN** it still occupies one dialogue slot and wraps only when its rendered width requires it

### Requirement: Multi-line subtitle diagnostics
The pipeline SHALL expose diagnostics for the number of recognized multi-line blocks, the number of cross-frame fragments merged into a block, and the number of fragments that could not be attributed to the current block.

#### Scenario: Multi-line block counted
- **WHEN** OCR returns a block containing more than one physical line
- **THEN** the multi-line-block diagnostic increases

#### Scenario: Merged fragment counted
- **WHEN** a cross-frame fragment is merged into the current block
- **THEN** the merged-fragment diagnostic increases

#### Scenario: Unmatched fragment counted
- **WHEN** a fragment is not merged because it does not match the current block
- **THEN** the unmatched-fragment diagnostic increases and the fragment can become a new subtitle

### Requirement: Rendered-line deduplication
The pipeline SHALL split each finished translation into rendered physical lines and drop a line whose whitespace-insensitive identity matches the immediately preceding kept line within that same translation. Remaining lines SHALL keep their original spacing and SHALL be stored and displayed as the translation. A whitespace-only difference SHALL count as the same line identity. The pipeline SHALL NOT drop a rendered line because it matches a translation displayed for a different source line.

#### Scenario: Internal duplicate in the first translation
- **WHEN** no finished translation is visible and the first finished translation contains two identical rendered lines A and A
- **THEN** the translation is stored and displayed as one line A in one row

#### Scenario: Spacing variant of the last line
- **WHEN** a finished translation contains `-Нет` followed by `- Нет` as the last line
- **THEN** the spacing variant is dropped as an internal duplicate

#### Scenario: Mixed repeated and new lines
- **WHEN** a new finished translation contains A followed by A and then a different line B
- **THEN** only A and B are stored and displayed for the new line

#### Scenario: Internal duplicate with a different previous line
- **WHEN** translated line B is visible and a new finished translation contains A followed by A
- **THEN** the translation is stored and displayed as one line A

#### Scenario: Distinct multi-line translation
- **WHEN** a new finished translation contains different rendered lines
- **THEN** all of its lines are preserved

#### Scenario: Repeated translation from a different source
- **WHEN** a new source line translates to the same rendered text as the newest displayed line from a different source
- **THEN** the new translation is stored and displayed in its own row

### Requirement: Distinct-source identical translations
The pipeline SHALL keep a translated line whose source text differs from another visible line, even when both translations render identically. The new line SHALL receive its own visible slot and panel row. Source-level duplicate and near-duplicate suppression SHALL remain the only mechanisms that merge repeated source text.

#### Scenario: Two dialogue lines share a translation
- **WHEN** two adjacent source lines differ but both translate to `Yes.`
- **THEN** both translated rows are retained in recognition order

### Requirement: Punctuation- and affix-insensitive phrase identity

OCR variants of the newest active line that differ only in punctuation, whitespace, or one short all-uppercase digit-free token at either end SHALL keep the same dialogue line when the remaining alphanumeric content and digits match and the core has at least eight alphanumeric characters. A trailing affix is tolerated only after sentence punctuation.

#### Scenario: Dropped terminal punctuation

- **WHEN** the newest line source is `It's not good Sal.` and OCR reports `It's not good Sal`
- **THEN** the pipeline keeps one dialogue line and one visible slot
- **AND** no translation request is started

#### Scenario: Short uppercase prefix added

- **WHEN** the newest line source is `Eliminate more than 8 targets for a new highscore!` and OCR reports `GIN Eliminate more than 8 targets for a new highscore!`
- **THEN** the pipeline keeps one dialogue line and one visible slot
- **AND** no translation request is started

#### Scenario: Short uppercase suffix added

- **WHEN** the newest line source is `Hahahahahaha!` and OCR reports `Hahahahahaha! HUD`
- **THEN** the pipeline keeps one dialogue line and one visible slot
- **AND** no translation request is started

### Requirement: Phrase identity exclusions

OCR variants that do not meet the phrase-identity conditions, including a digit change, a non-uppercase or digit-bearing affix, more than one affix, a core shorter than eight alphanumeric characters, or genuinely different text, SHALL NOT be suppressed by phrase identity and SHALL proceed through the normal subtitle rules.

#### Scenario: Digit change is a new subtitle

- **WHEN** the newest line source is `Only 10` and OCR reports `Only 9`
- **THEN** a new subtitle candidate is created
- **AND** it is translated independently

#### Scenario: Genuine growth is not phrase identity

- **WHEN** the newest line source is `I don't know` and OCR reports `I don't know why`
- **THEN** the line grows normally and is translated again
- **AND** the phrase-identity suppression is not applied

#### Scenario: Interior text change is a new subtitle

- **WHEN** the newest line source is `Open the door.` and OCR reports `Close the window.`
- **THEN** a new subtitle candidate is created

#### Scenario: Short line with an affix is not phrase identity

- **WHEN** the newest line source is `Hi!` and OCR reports `GIN Hi!`
- **THEN** the variant is not suppressed by phrase identity
- **AND** it is translated again through the normal growth or new-line rules

### Requirement: Phrase identity preserves line state

On a phrase-identity match, the pipeline SHALL refresh the line without changing its revision, translation request, or visible slot, and SHALL use the candidate text with any stripped affix removed as the line source. A re-report that does not match SHALL proceed through the normal growth, jitter, truncation, merge, and new-line rules.

#### Scenario: Punctuation variant updates the source

- **WHEN** the newest line source is `It's not good Sal.` and OCR reports `It's not good Sal`
- **THEN** the line source becomes `It's not good Sal`
- **AND** the line revision and translation request are unchanged

#### Scenario: Stripped affix is not stored

- **WHEN** a variant matches only after a short uppercase affix is stripped
- **THEN** the line source is the candidate text without that affix
- **AND** the affix does not appear in the panel source

#### Scenario: Displayed line is not duplicated

- **WHEN** a phrase-identity variant arrives after the line is already displayed
- **THEN** the line is refreshed in place
- **AND** it does not appear twice in the panel

### Requirement: Phrase variant diagnostics

The pipeline SHALL expose the number of OCR re-reports suppressed by phrase identity and SHALL expose the most recent discard reason. A suppressed variant SHALL increment the counter and report a `phrase` skip reason. A variant that becomes growth, a new subtitle, or a digit-driven retranslation SHALL NOT increment the counter.

#### Scenario: Suppressed punctuation variant

- **WHEN** a punctuation-only re-report of the newest line is suppressed by phrase identity
- **THEN** the phrase-variant counter increases and the skip reason reports `phrase`

#### Scenario: Digit change is not counted

- **WHEN** a re-report changes a digit in the newest line
- **THEN** the phrase-variant counter does not increase

#### Scenario: Growth is not counted

- **WHEN** a re-report grows the newest line
- **THEN** the phrase-variant counter does not increase

### Requirement: In-place recognized-block gating

In in-place mode the pipeline SHALL apply the active profile filters and dialogue-plausibility rules to each recognized block's text before reconciliation, queueing, cache reuse, or translation. A block that fails either check SHALL NOT create or update a card, request a translation, or reuse a cached translation. When every block fails, the overlay SHALL hide through the in-place no-text path.

#### Scenario: Filtered plate block

- **WHEN** in-place OCR returns only a vehicle plate and a profile filter matches it
- **THEN** no translation is requested, no card is created, and the filter skip reason is recorded

#### Scenario: Unfiltered plate-like block

- **WHEN** in-place OCR returns a plate-like string such as `LC5241` and no profile filter matches it
- **THEN** the plausibility rules reject it, so no translation is requested and no card is created

#### Scenario: HUD counter block

- **WHEN** in-place OCR returns a counter-like string such as `01:03`
- **THEN** the plausibility rules reject it, so no translation is requested and no card is created

#### Scenario: Dialogue block still passes

- **WHEN** in-place OCR returns a plausible dialogue block
- **THEN** the block is queued and translated as before

#### Scenario: Filter leaves plausible text

- **WHEN** in-place OCR returns `GET IN THE CAR LC 5241` and a profile filter matches only the plate
- **THEN** the plate is removed and the remaining text is translated and rendered in place

#### Scenario: Every block fails

- **WHEN** every recognized in-place block fails a filter or the plausibility rules
- **THEN** no translation is requested
- **AND** the overlay follows the in-place no-text behavior
- **AND** capture keeps watching for the next result

### Requirement: In-place rejected-block cleanup

When a block that is displayed or awaiting translation stops passing the in-place text checks, the pipeline SHALL cancel its pending request and remove it from current-frame content. A late translation for that block SHALL NOT be shown.

#### Scenario: Displayed block becomes filtered

- **WHEN** a card is visible for a block and the next recognition at that position is emptied by a profile filter
- **THEN** the old card is no longer part of current-frame content
- **AND** any pending request for it is cancelled

#### Scenario: Pending block becomes implausible

- **WHEN** a translation is pending for a block and the next recognition at that position becomes implausible
- **THEN** the pending request is cancelled
- **AND** its late result is not rendered as a card

### Requirement: In-place line grouping modes

In in-place mode the pipeline SHALL group vertically adjacent recognized blocks into display blocks according to the active profile's `overlay.in_place_grouping` mode before filtering, reconciliation, queueing, and translation. In `nearby` mode it SHALL merge blocks that overlap horizontally and sit within half the taller block height. In `background` mode it SHALL merge only blocks that the frame shows on one continuous background plate. Panel mode SHALL be unaffected.

#### Scenario: Nearby merges one dialogue box

- **WHEN** the profile uses `nearby` and two recognized lines in one dialogue box sit within half a line height
- **THEN** the lines become one display block with a combined rectangle
- **AND** one translation is requested for the combined text

#### Scenario: Nearby merges different plates

- **WHEN** the profile uses `nearby` and a speaker name tab sits directly above the dialogue text
- **THEN** the name and the text become one display block

#### Scenario: Background merges one plate

- **WHEN** the profile uses `background` and two recognized lines sit inside one dialogue box with the same background between them
- **THEN** the lines become one display block and one translation

#### Scenario: Background keeps choice bubbles separate

- **WHEN** the profile uses `background` and two answer bubbles have a different background between them
- **THEN** each bubble remains a separate display block
- **AND** each bubble gets its own translation and card

#### Scenario: Background keeps the name separate

- **WHEN** the profile uses `background` and a speaker name is drawn on a tab whose background differs from the dialogue box below it
- **THEN** the name remains a separate display block

#### Scenario: Grouped block is one translation unit

- **WHEN** several recognized blocks are grouped into one display block
- **THEN** the pipeline applies filters and plausibility rules to the combined text once
- **AND** it requests one translation and draws one card for that block

#### Scenario: Panel mode unaffected

- **WHEN** the profile uses panel mode
- **THEN** recognized blocks and dialogue lines behave as before

### Requirement: In-place background plate detection

In `background` mode the pipeline SHALL compare the pixels of the captured frame inside the upper block, inside the lower block, and in the gap band between them. It SHALL merge the blocks only when the gap band is uniform and its color is close to both block interiors; a different or non-uniform gap SHALL keep them separate. When the captured frame is unavailable, the pipeline SHALL use `nearby` behavior. It SHALL count pairs that background grouping kept separate in the pipeline diagnostics.

#### Scenario: Uniform gap matches both interiors

- **WHEN** the gap band between two stacked blocks has one uniform color close to the background inside both blocks
- **THEN** the blocks are merged into one display block

#### Scenario: Gap differs from the blocks

- **WHEN** the two blocks have light interiors and the gap band is dark
- **THEN** the blocks remain separate

#### Scenario: Gap is not uniform

- **WHEN** the gap band contains several colors, a visible edge, or a strong gradient
- **THEN** the blocks remain separate

#### Scenario: Frame unavailable

- **WHEN** background grouping runs without a captured frame for the OCR result
- **THEN** it groups the blocks with the `nearby` rule

#### Scenario: Separation is diagnosable

- **WHEN** background grouping keeps a candidate pair separate
- **THEN** the pipeline diagnostics count that separation

### Requirement: In-place block translation

In in-place mode the pipeline SHALL treat each display block — a recognized block after
line grouping — as an independent translation unit and SHALL keep its source geometry
attached to the translation. It SHALL reuse a translation for an unchanged block across
frames, discard results for removed blocks, and bound concurrent requests by the
configured in-flight limit.

#### Scenario: Multiple blocks

- **WHEN** OCR returns two retained blocks that the active grouping keeps separate
- **THEN** the pipeline requests and tracks two translations
- **AND** each translation remains associated with its source rectangle

#### Scenario: Unchanged block

- **WHEN** the same block text and rectangle reappear in a later frame
- **THEN** its existing translation is reused
- **AND** no new translation request is made for it

#### Scenario: Block disappears

- **WHEN** a block disappears before its translation completes
- **THEN** its request is cancelled or its late result is discarded
- **AND** no card is shown for it

#### Scenario: Concurrency is bounded

- **WHEN** the current frame contains more blocks than the configured in-flight limit
- **THEN** the number of active translation requests does not exceed that limit

### Requirement: In-place block reconciliation

Across consecutive frames the pipeline SHALL match blocks by normalized text and overlapping geometry, treating minor OCR re-read variation as the same block. A matched re-read SHALL keep its card identity and translation and update its geometry; genuinely changed text SHALL create a new translation. Duplicate or overlapping blocks SHALL be represented once.

#### Scenario: Block moves

- **WHEN** a retained block keeps its text but its rectangle moves
- **THEN** its translation is retained
- **AND** the attached rectangle is updated

#### Scenario: OCR punctuation variant

- **WHEN** a block reappears with the same text except for whitespace or punctuation
- **THEN** its existing card, identity, and translation are retained
- **AND** no second translation is requested
- **AND** the old translation is not shown as a previous phrase

#### Scenario: OCR character variant

- **WHEN** a longer block reappears with a small character-level OCR misread and an overlapping rectangle
- **THEN** its existing card, identity, and translation are retained
- **AND** no second translation is requested

#### Scenario: Variant while translation is pending

- **WHEN** an OCR variant arrives before the first translation completes
- **THEN** the pending request remains the only request for that block
- **AND** the result is shown once

#### Scenario: Text changes

- **WHEN** a block's normalized text changes beyond OCR re-read variation
- **THEN** a new translation is requested
- **AND** the previous translation is not shown for the new text

#### Scenario: Duplicate blocks

- **WHEN** two recognized blocks have the same normalized text in one result
- **THEN** they are represented by one in-place entry
- **AND** one card is drawn

#### Scenario: Reading order changes

- **WHEN** retained blocks are reordered between frames
- **THEN** their display order follows the current reading order
- **AND** their translations are preserved

### Requirement: In-place mode bypasses panel lifecycle

In in-place mode the pipeline SHALL NOT reserve display slots, enforce minimum visible
time, keep previous or pending panel entries, or record translation history. It SHALL
emit only current-frame in-place content and SHALL hide the in-place overlay when the
current result has no blocks.

#### Scenario: No history record

- **WHEN** an in-place translation is displayed
- **THEN** no translation-history record is created
- **AND** the history reader does not gain an entry for it

#### Scenario: No minimum visible time

- **WHEN** a block is replaced by a new block
- **THEN** the new translation is shown without waiting for the panel minimum visible
  time

#### Scenario: No current blocks

- **WHEN** OCR produces no text or all blocks are filtered out
- **THEN** the in-place overlay is hidden
- **AND** the pipeline continues watching for the next result

#### Scenario: Panel mode unchanged

- **WHEN** the profile uses panel mode
- **THEN** display slots, pacing, placeholders, and history continue to behave as before
