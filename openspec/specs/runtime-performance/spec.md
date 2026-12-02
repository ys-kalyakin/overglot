# runtime-performance Specification

## Purpose

Makes Overglot's live system load measurable, attributable to a pipeline stage,
and low while no dialogue work is pending.

## Requirements

### Requirement: Live process load measurement
The project SHALL provide a measurement script that samples a running Overglot process tree and reports user and system CPU, resident memory, thread count, and context switches over a configurable window. It SHALL separate the application from the capture child and SHALL work on a release build without changing application settings.

#### Scenario: Measure a running game session
- **WHEN** the script runs against an Overglot process with capture active
- **THEN** it prints one row per sampled process and an aggregate row with CPU share, RSS, threads, and context switches

#### Scenario: Capture child is reported separately
- **WHEN** the GStreamer child process is alive during the measurement
- **THEN** its CPU and memory are reported separately from the application and are also included in the aggregate

#### Scenario: Process is absent
- **WHEN** no process matches the requested name or PID
- **THEN** the script exits non-zero with an error and prints no measurement rows

#### Scenario: Measurement self-check
- **WHEN** the script runs its self-check mode
- **THEN** it samples a short-lived child process, verifies that CPU and memory fields are populated, and exits zero only when the check passes

### Requirement: Per-stage work accounting
Pipeline diagnostics SHALL expose cumulative time and run counts for OCR, translation, and overlay rendering, together with forwarded and skipped frame counts. The periodic diagnostics log SHALL report per-stage averages derived from those totals. These values SHALL be available in a release build.

#### Scenario: OCR average
- **WHEN** several recognition passes complete
- **THEN** diagnostics contain the total OCR time and count, and the periodic log shows the average OCR duration

#### Scenario: Translation average
- **WHEN** translation requests complete
- **THEN** diagnostics contain the total translation time and count, including time to first streamed token, and the periodic log shows their averages

#### Scenario: Overlay average
- **WHEN** overlay panels are rendered
- **THEN** diagnostics contain the total render time and count, and the periodic log shows the average render duration

#### Scenario: No work yet
- **WHEN** no OCR, translation, or overlay work has run
- **THEN** totals and counts are zero and the log reports no average instead of dividing by zero

#### Scenario: Frame attribution
- **WHEN** capture delivers frames that the pipeline forwards, skips as unchanged, skips while OCR is busy, or skips while idle-locked
- **THEN** diagnostics report each count separately

### Requirement: Reference scenarios and baseline
The project SHALL define reference load scenarios for paused, static capture, animated gameplay without subtitles, active dialogue, and settings open, and SHALL record a baseline for each in both language editions of the performance guide. The record SHALL name the machine, build profile, capture rate, region, and OCR threads. An optimization SHALL report before and after numbers for the same scenario, including the capture child.

#### Scenario: Baseline is published
- **WHEN** a reader opens the performance page
- **THEN** both language editions show the reference machine, scenario table, and measurement commands

#### Scenario: Animated gameplay without subtitles is covered
- **WHEN** a reader compares CPU during gameplay
- **THEN** the scenario table includes animated gameplay without subtitles separately from static capture and active dialogue

#### Scenario: Optimization is evidenced
- **WHEN** a change claims lower system load
- **THEN** the change record includes the same-scenario before and after measurements, including the capture child

#### Scenario: Baseline is reproducible
- **WHEN** another machine records the same scenarios with the documented commands
- **THEN** its numbers are reported separately rather than replacing the reference machine's baseline

### Requirement: Unified runtime wake channel

The runtime SHALL block on one shared wake channel instead of polling for events.
Command, capture, OCR, translation, overlay, picker, positioner, history, and
engine-probe producers SHALL publish their event before signaling the channel.
Signals MAY coalesce while the runtime is busy, but no published event may be
lost. After every wake, the runtime SHALL drain all queued commands and events.

#### Scenario: OCR result wakes an idle runtime
- **WHEN** OCR completes while the runtime is blocked with no pending local work
- **THEN** the runtime processes the result without waiting for the next capture sample

#### Scenario: Translation delta wakes an idle runtime
- **WHEN** a provider streams a delta or finishes a request while the runtime is blocked
- **THEN** the runtime processes the translation event immediately

#### Scenario: Capture frame and stream end wake the runtime
- **WHEN** the capture reader publishes a frame or marks the stream ended
- **THEN** the runtime wakes and observes the new frame or end state

#### Scenario: Overlay event wakes the runtime
- **WHEN** overlay rendering completes, is superseded, or fails
- **THEN** the runtime wakes and updates the pipeline diagnostics or overlay state

#### Scenario: Interactive result wakes the runtime
- **WHEN** a picker, positioner, history, control, or tray command produces a result
- **THEN** the runtime wakes and handles it without waiting for a sample deadline

#### Scenario: Coalesced signals lose no event
- **WHEN** several producers signal while the runtime is already awake
- **THEN** the runtime drains every published event and handles each one

#### Scenario: Engine probe result wakes the runtime
- **WHEN** a background engine health probe finishes
- **THEN** the runtime wakes and publishes the updated engine state

### Requirement: Deadline-driven wake timeout

While blocked on the wake channel, the runtime SHALL use the nearest real deadline
as its timeout. Deadlines SHALL include the next capture sample, pipeline settle and
display timers, capture start/stall watchdogs, the pending capture gate, periodic
setup, engine probes, and diagnostics logging. A due deadline SHALL be serviced
without an external event, and an event SHALL be serviced before a later deadline.

#### Scenario: Capture sample deadline
- **WHEN** the next capture sample is due and no event arrives first
- **THEN** the runtime wakes at that deadline and forwards at the configured cadence

#### Scenario: Display timer deadline
- **WHEN** a visible line is held by `min_visible` or an in-place transition is pending
- **THEN** the runtime wakes when that timer expires rather than sleeping until the next sample

#### Scenario: Capture watchdog deadline
- **WHEN** capture is starting, has not delivered its first frame, or has stalled
- **THEN** the runtime wakes at the watchdog deadline and reports the failure

#### Scenario: Event arrives before a deadline
- **WHEN** a producer signals while the runtime is waiting with a later timeout
- **THEN** the runtime handles the event first and recomputes the remaining wait

### Requirement: Idle runtime wakeup

When no local work is pending, the runtime SHALL wait on the shared wake channel
until an event arrives or the nearest real deadline expires. It SHALL NOT wake at a
fixed cadence solely to discover events. When local OCR, display, reveal, settling,
or in-place work is pending, the runtime SHALL service it at the active cadence.
Capture sampling, command handling, and streaming translation SHALL remain
responsive.

#### Scenario: Static dialogue
- **WHEN** static capture is active, no pipeline work is pending, and the next sample is 250 ms away
- **THEN** the runtime does not wake solely for its own poll before that deadline

#### Scenario: Work becomes pending
- **WHEN** an OCR result, settling timer, display update, or reveal update becomes pending
- **THEN** the runtime wakes and services it without waiting for the next sample deadline

#### Scenario: Waiting only for a provider reply
- **WHEN** translation is in flight or queued and no local OCR or display work is pending
- **THEN** the runtime wakes for streamed deltas and the completion instead of polling for them

#### Scenario: Control command during idle
- **WHEN** a tray or control-socket command arrives while the runtime is waiting for a sample deadline
- **THEN** the command is handled without waiting for that deadline

#### Scenario: Sampling rate is preserved
- **WHEN** capture is configured at 4 frames per second and no idle ladder is active
- **THEN** frames are forwarded at that cadence within normal timer jitter

#### Scenario: Paused capture
- **WHEN** the user pauses the pipeline
- **THEN** the runtime blocks until an event or a real deadline while capture remains available for resume

### Requirement: Runtime CPU budget
On the reference machine, with the release build, the default profile, the documented reference capture rate and two OCR threads, total CPU SHALL NOT exceed 2% while subtitles are static or absent, and SHALL NOT exceed 10% during animated gameplay without subtitles or during active dialogue. The runtime process alone SHALL NOT exceed 8% in the two active scenarios. With the settings window open and idle, the settings process SHALL NOT exceed 1% and the runtime SHALL NOT exceed 2%.

#### Scenario: Static text or no text
- **WHEN** the overlay has been idle for at least 10 seconds and the subtitle content has not changed
- **THEN** the application uses at most 1.5% of one core, the capture child uses at most 0.5%, and their combined CPU is at most 2%

#### Scenario: Animated gameplay without subtitles
- **WHEN** the game renders continuous motion for 30 seconds and no subtitle text is present
- **THEN** the application uses at most 8% of one core and the application plus capture child use at most 10%

#### Scenario: Active dialogue
- **WHEN** a new subtitle line appears every 900 milliseconds for 30 seconds
- **THEN** the application uses at most 8% of one core and the application plus capture child use at most 10%

#### Scenario: Settings open
- **WHEN** the settings window is open and no operation is pending for 30 seconds
- **THEN** the settings process uses at most 1% of one core and the runtime application uses at most 2%

#### Scenario: Subtitle onset
- **WHEN** a new subtitle line appears while OCR is locked or backed off
- **THEN** the overlay shows the recognized line within 1.2 seconds at the 95th percentile

### Requirement: Adaptive OCR scheduling diagnostics
Release-build diagnostics SHALL report how many OCR passes were dispatched, skipped because recognized text was stable, skipped because no text was present, and deferred by the dispatch interval. The periodic log SHALL report the average and 95th-percentile interval between OCR dispatches and the active lock or backoff reason.

#### Scenario: Stable text is visible
- **WHEN** OCR recognizes the same text on consecutive passes and the subtitle band stops changing
- **THEN** the dispatched count stops increasing and the stable-skip count increases

#### Scenario: No text is visible
- **WHEN** OCR returns no text on consecutive passes
- **THEN** diagnostics report the no-text backoff state and the probe interval in effect

#### Scenario: Dispatch interval
- **WHEN** several OCR passes complete
- **THEN** the periodic log reports the average and 95th-percentile interval between dispatches

#### Scenario: Release availability
- **WHEN** the release binary runs with diagnostics enabled
- **THEN** the scheduling counts and intervals are present in the periodic log

### Requirement: Capture responsiveness during adaptive OCR
While OCR is locked, backed off, or in flight, capture SHALL continue at the configured frame rate and every forwarded frame SHALL be observed by the change gate. A change inside the subtitle band SHALL dispatch OCR without waiting for the current OCR probe interval. Capture SHALL NOT be slowed to the OCR probe interval.

#### Scenario: New line during deep lock
- **WHEN** the pipeline is locked on static text with a long OCR probe interval and a new subtitle line appears
- **THEN** the next captured frame observes the band change and dispatches OCR immediately, without waiting for the band to settle or for the OCR probe interval

#### Scenario: Background motion during lock
- **WHEN** the game animates outside the current subtitle band while the recognized text is stable
- **THEN** capture continues normally and no OCR pass is dispatched

#### Scenario: Slow recognition
- **WHEN** an OCR pass takes longer than one capture interval
- **THEN** capture keeps sampling and the pipeline processes the most recent frame after the pass completes
