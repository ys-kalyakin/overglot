# Spec Delta

## ADDED Requirements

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

## MODIFIED Requirements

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
