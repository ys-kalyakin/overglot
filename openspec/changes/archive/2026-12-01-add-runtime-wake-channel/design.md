# Design

## Context

See `proposal.md` for motivation and `specs/runtime-performance/spec.md` for the
behavior contract.

The runtime is a synchronous actor over several private `std::sync::mpsc` channels.
Capture exposes a latest-frame slot, OCR/translation/overlay expose `try_event`, and
picker/positioner/history expose `try_result`. `Runtime::run` currently sleeps in
`command_rx.recv_timeout(poll_delay())`, then polls every source even when nothing
happened. `poll_delay` is 20 ms for local work, 50 ms while waiting on a provider,
250 ms otherwise, clamped by the next sample and `Pipeline::next_deadline_ms`.

The previous change reduced idle context switches from ~50/s to ~4/s. The remaining
wakes are mostly timeouts, not events. The reference measurement is 4.3 ctx/s static,
11.8 ctx/s active, with app CPU 1.66% static and ~12.4% active.

Two deadline gaps matter for an event-driven loop:

- `pump_display` holds the current slot until `min_visible_ms`; this deadline is not
  in `next_deadline_ms`.
- An in-place transition waits for `IN_PLACE_TRANSITION_MS` and returns without
  setting `in_place_show_deadline`, so the 20 ms poll currently masks it.

## Goals / Non-Goals

**Goals:**

- Block the runtime until a producer publishes an event or a real deadline expires.
- Cover every event source that can change runtime state.
- Preserve command handling, 4 fps sampling, watchdog timing, and streaming
  translation responsiveness.
- Make missed-timer stalls impossible or test-visible, not timing-dependent.

**Non-Goals:**

- A Tokio/async rewrite of the runtime or the blocking GTK/portal/tray code.
- Removing the capture frame-buffer zero-fill; that is the next independent CPU
  optimization.
- Changing provider HTTP behavior, sampling defaults, or overlay rendering.
- Guaranteeing 50 ms partial-delta refresh; the final translation remains
  authoritative.

## Decisions

### D1: Coalescing wake primitive in `overglot-core`

Add `Wake` as a cloneable handle over `std::sync::mpsc::sync_channel(1)`:

```rust
pub struct Wake { tx: Option<SyncSender<()>> }

impl Wake {
    pub fn channel() -> (Wake, Receiver<()>);
    pub fn wake(&self); // try_send(()), ignore Full/Disconnected
}
```

`Wake::default()` is a no-op so CLI tools, tests, and existing constructors keep
working. A capacity of one means repeated signals coalesce while the runtime is
busy; the event itself is already published, and the runtime drains every source
after a wake.

Also add a small `WakingSender<T>` that owns a `std::sync::mpsc::Sender<T>` and a
`Wake`, and sends the value before waking. Most producers (OCR, translation, picker,
positioner, history, engine probes, command threads) use it, so the publish-then-wake
order is structural rather than repeated by hand. The overlay uses its existing
calloop event sender and gets a local equivalent wrapper.

Rejected: `tokio::sync::Notify` (pulls Tokio into core/capture/overlay, which are
blocking), a crossbeam select loop (new dependency, no stronger guarantee), and a
per-source waker (more channels without solving the common wait).

### D2: One runtime wait, then drain everything

`Runtime` owns `wake: Wake` and `wake_rx: Receiver<()>`. The loop waits on
`wake_rx.recv_timeout(self.wait_duration())`; after any wake it drains all queued
`RuntimeCommand`s with `try_recv`, then runs the existing poll functions once,
recomputes the wait, and blocks again. A zero timeout is allowed when a deadline is
already due.

Commands move through a `CommandSender { tx, wake }` wrapper that sends the command
and then wakes. Control, tray, OCR/translation loader threads, and the capture
starter all use the wrapper, so a command can never sit behind a sample deadline.
`handle_command` keeps its current ordering and quit semantics.

`wait_duration()` replaces `poll_delay()` and takes the minimum of:

- next capture sample, only while the pipeline is forwarding frames;
- `Pipeline::next_deadline_ms()`;
- capture start watchdog, first-frame deadline, and stall deadline;
- pending capture-gate deadline;
- next periodic setup check;
- next engine probe and diagnostics log.

It is capped at the 2 s housekeeping interval, not at 250 ms. Polling for a source
that is not otherwise woken is a bug, not a fallback.

Rejected: keeping a small fixed timeout as a safety net. That would preserve the
behavior this change is meant to remove and hide missing wake sources.

### D3: Producer plumbing

| Source | Change |
|---|---|
| Commands | `CommandSender = WakingSender<RuntimeCommand>`; send then wake |
| Capture frames/end | `LatestFrame` carries a `Wake`, wakes after publish/end; `CaptureBackend::set_wake` default no-op, portal override |
| OCR | `OcrService::start_with_wake`; worker uses `WakingSender` for warmup/results; existing `start` keeps no-op |
| Translation | `TranslationService::with_wake`; delta sink and finished sender use `WakingSender` |
| Overlay | `OverlayBackend::set_wake` default no-op; layer-shell event sink wakes after render/superseded/failure |
| Picker/positioner/history | `start_with_wake`; result sender uses `WakingSender`; existing `start` delegates to a no-op wake |
| Engine probe | `OllamaProbe` stores a wake and uses `WakingSender` for probe results |
| Tray/control | use `CommandSender` |

The overlay's existing calloop `Ping` stays; it wakes the overlay thread for Wayland,
not the runtime. `LatestFrame` remains latest-only: a burst coalesces to the newest
frame, and the wake only says “something changed”.

Default no-op methods/constructors keep CLI entry points, settings UI, examples, and
existing tests source-compatible.

### D4: Complete the pipeline timer surface

Extend `Pipeline::next_deadline_ms()` to include:

- displayed/visible line hold deadlines from `line_visible_since` plus
  `min_visible_ms`, so display eviction and `current_holds_display` do not stall;
- in-place visible `min_visible_ms` and the previous-card transition `until_ms`;
- the existing settle, linger, hide, and show deadlines.

If any `on_tick` path can return while waiting for time to pass, it must either set
a deadline field or be covered by one of the above. Unit tests drive a fake clock
through display hold, in-place transition, linger, settle, and missing-text hide.

### D5: Verification

- Unit tests for `Wake` coalescing and the publish-then-wake order.
- Fake producer tests for each wake source, plus a `CommandSender` wake test.
- `wait_duration` tests for sample, pipeline, capture watchdog, setup, and probe
  deadlines.
- Existing runtime/pipeline suites; full workspace commands.
- Reference before/after: paused, static capture, active DeepSeek dialogue, settings
  open; record CPU, capture child, context switches, RSS, and sampling interval.
  Acceptance: idle context switches approach the capture frame rate instead of a
  fixed poll, with no CPU or sampling regression and no delayed control commands.

## Risks / Trade-offs

- **Lost wake if a producer signals before publishing** → enforce and test the
  publish-then-wake order; the runtime drains after every wake.
- **Missed timer stalls the pipeline** → complete `next_deadline_ms` and add fake
  clock tests for every `on_tick` deadline.
- **A producer is forgotten** → `wait_duration` has no polling fallback; tests and
  the event-source table make omissions visible. Treat a new async source as
  requiring a wake hook.
- **Wake storm from translation deltas** → capacity-1 coalescing plus draining;
  measure active context switches and TTFT.
- **Trait changes break external implementors** → `set_wake` has a default no-op and
  `start_with_wake` is additive; existing constructors delegate.
- **Wake channel shutdown** → runtime holds the `Wake` handle, so `recv_timeout`
  cannot disconnect while it runs; producers ignore send failures.

## Migration Plan

1. Add `Wake` and its tests without changing behavior.
2. Add wake hooks with no-op defaults and wire producers one at a time.
3. Switch the runtime loop to `wake_rx` and `wait_duration`; keep `poll_delay` only
   until the switch is verified, then remove it.
4. Complete pipeline deadlines before relying on event-only waits.
5. Re-run the reference scenarios and update both performance pages.

Rollback is the reverse: restore the `command_rx.recv_timeout(poll_delay())` loop;
the producer hooks are inert when no runtime wake receiver is present.

## Open Questions

None. The remaining capture-buffer zero-fill optimization is intentionally a
separate change.
