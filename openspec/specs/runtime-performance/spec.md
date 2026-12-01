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
The project SHALL define reference load scenarios for paused, static capture, active dialogue, and settings open, and SHALL record a baseline for each in both language editions of the performance guide. The record SHALL name the machine, build profile, capture rate, region, and OCR threads. An optimization SHALL report before and after numbers for the same scenario.

#### Scenario: Baseline is published
- **WHEN** a reader opens the performance page
- **THEN** both language editions show the reference machine, scenario table, and measurement commands

#### Scenario: Optimization is evidenced
- **WHEN** a change claims lower system load
- **THEN** the change record includes the same-scenario before and after measurements, including the capture child

#### Scenario: Baseline is reproducible
- **WHEN** another machine records the same scenarios with the documented commands
- **THEN** its numbers are reported separately rather than replacing the reference machine's baseline

### Requirement: Idle runtime wakeup
When no OCR, translation, settling, reveal, or display work is pending, the runtime SHALL wait for the next capture sample deadline or an incoming command instead of waking at the active 20 ms cadence. It SHALL return to a 20 ms cadence when local OCR, display, or reveal work is pending, and MAY use up to 50 ms while only waiting for a translation reply. Capture sampling, command handling, and streaming translation SHALL remain responsive.

#### Scenario: Static dialogue
- **WHEN** static capture is active, no pipeline work is pending, and the next sample is 250 ms away
- **THEN** the runtime does not wake solely for its own poll before that deadline

#### Scenario: Work becomes pending
- **WHEN** an OCR result, settling timer, display update, or reveal update is pending
- **THEN** the runtime services those events at the 20 ms active cadence

#### Scenario: Waiting only for a provider reply
- **WHEN** translation is in flight or queued and no local OCR or display work is pending
- **THEN** the runtime polls at no more than 50 ms and streamed deltas remain responsive

#### Scenario: Control command during idle
- **WHEN** a tray or control-socket command arrives while the runtime is waiting for a sample deadline
- **THEN** the command is handled without waiting for that deadline

#### Scenario: Sampling rate is preserved
- **WHEN** capture is configured at 4 frames per second and no idle ladder is active
- **THEN** frames are forwarded at that cadence within normal timer jitter

#### Scenario: Paused capture
- **WHEN** the user pauses the pipeline
- **THEN** the runtime uses the idle cadence while capture remains available for resume
