# Proposal

## Why

The runtime still wakes on a timeout to discover work that other threads have already
queued. Every event source has its own private channel and no shared signal, so idle
and provider-wait periods pay context switches for polling instead of sleeping until
the next real event or deadline. The previous change cut the fixed 20 ms cadence to
4–13 context switches per second; an event-driven wait is the next step.

## What Changes

- Add a small coalescing `Wake` primitive in `overglot-core`: producers publish their
  event first, then signal a single runtime wake channel.
- Wire the wake through capture frames and stream end, OCR results, translation
  deltas/finish, overlay events, picker/positioner/history results, engine health
  probes, and control/tray commands.
- Replace the runtime's `recv_timeout(poll_delay)` loop with one wait on the wake
  channel, bounded by the nearest capture sample, pipeline timer, capture watchdog,
  setup check, or probe deadline. Drain all queued commands and events after a wake.
- Complete `Pipeline::next_deadline_ms()` so display `min_visible` and in-place
  transition timers are not missed when the runtime is event-driven.
- Keep the current active cadence for local work only where a timer does not yet
  express the deadline; preserve 4 fps sampling, control responsiveness, and
  streaming translation.
- Record before/after idle and active context switches and CPU on the reference
  machine, and update both performance guide editions.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `runtime-performance`: replace the polling-based idle wakeup requirement with a
  unified wake-channel requirement, including event-source coverage, coalescing,
  timer deadlines, and responsiveness scenarios.

## Impact

- `overglot-core`: new `Wake` type; default `set_wake` hooks on `CaptureBackend` and
  `OverlayBackend`.
- `overglot-capture`: `LatestFrame` wakes on publish/end; portal backend accepts a
  wake.
- `overglot-overlay`: layer-shell event sink, picker, positioner, and history sessions
  accept a wake; existing `start` entry points keep working.
- `overglot-app`: runtime loop and wait-deadline calculation, command sender wrapper,
  OCR/translation/engine-probe constructors, pipeline deadline coverage, tests.
- No new dependencies. CLI, settings UI, and existing test constructors keep their
  current behavior.
