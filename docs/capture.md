# Capture

Capture goes through the XDG Desktop Portal ScreenCast interface and PipeWire.
The application never talks to KWin or DRM directly, so it works on any
compositor with a working portal backend. KDE Plasma 6.7+ on Wayland is the
supported target for this change.

## Runtime prerequisites

- `xdg-desktop-portal` and the desktop's ScreenCast backend (on KDE:
  `xdg-desktop-portal-kde`).
- PipeWire.
- GStreamer 1.20+ with the PipeWire source plugin, `videorate`,
  `videoconvert`, and `fdsink`; the `gst-launch-1.0` tool must be on `PATH`.

Package names vary:

| Distribution | Packages |
|---|---|
| Arch | `pipewire`, `xdg-desktop-portal`, `xdg-desktop-portal-kde`, `gstreamer`, `gst-plugins-base`, `gst-plugin-pipewire` |
| Fedora | `pipewire`, `xdg-desktop-portal`, `xdg-desktop-portal-kde`, `gstreamer1`, `gstreamer1-plugins-base`, `gstreamer1-plugin-pipewire` |
| Debian/Ubuntu | `pipewire`, `xdg-desktop-portal`, `xdg-desktop-portal-kde`, `gstreamer1.0-tools`, `gstreamer1.0-plugins-base`, `gstreamer1.0-pipewire` |

Verify the pieces:

```sh
gst-launch-1.0 --version
gst-inspect-1.0 pipewiresrc
gst-inspect-1.0 fdsink
```

The application runs `gst-launch-1.0` as a child process because the
GStreamer development headers are not required at build time. The portal fd is
inherited by the child under its current number after clearing `FD_CLOEXEC`,
and raw RGBA frames arrive on the child's stdout.

## Permission flow

The portal asks for permission once:

1. `CreateSession`.
2. `SelectSources` with monitor-only sources, hidden cursor, a single stream,
   and `PersistMode::ExplicitlyRevoked`.
3. `Start`; KDE shows the system capture dialog if no valid restore token was
   supplied.
4. The returned restore token is stored in `config.toml` (owner-only file).
   Later launches pass it to `SelectSources`; KDE normally returns a stream
   without showing the dialog.

Rules that prevent repeated dialogs:

- Request a **monitor**, never the portal's screen-area mode. The screen-area
  mode shows KDE's region picker every time.
- Never use the portal's virtual-screen mode; it creates an extra output.
- Select the subtitle rectangle with the fullscreen on-screen picker. The
  picker uses layer-shell, not the portal, so it never reopens a portal dialog;
  the selected region is stored as normalized fractions and reused.
- The capture action remains available after a grant. A stream that ends while
  restoring a token is treated as a dead token: it is cleared automatically so
  the next attempt opens one fresh permission dialog instead of hanging.
- Keep one capture session for the lifetime of the application. Pause stops
  sampling, not the portal session.
- Changing the game monitor to a different explicit connector is a capture
  target change. The old session stops, OCR and translation stop, the overlay
  hides, and the stored token is cleared because it belongs to the previous
  monitor. The next **Запросить захват** starts without a token and opens the
  system dialog. Selecting the same connector or **Авто** keeps the session.
- A token restore has a short deadline (about 30 seconds). If it produces no
  stream, the attempt is closed, the token is cleared, and the status asks for
  a new grant. A fresh request without a token keeps the longer interaction
  deadline for the system dialog. A timed-out attempt does not leave a portal
  request behind for the next attempt to collide with.
- An explicit request also ignores the stored token immediately when the last
  successful capture was on a different monitor than the configured one. It
  clears the grant and opens the dialog without waiting for the restore
  deadline; the last successful output is remembered for the running instance
  even after its stream ends.
- An explicit request supersedes a start that is still pending. The superseded
  portal attempt is cancelled, its session is closed, and exactly one fresh
  request starts without the old token. A slow or abandoned dialog therefore
  cannot make **Запросить захват** a silent no-op.
- A session counts as active only when it is on the configured output and has
  delivered a frame recently. A started session that produces no first frame
  within about 10 seconds, or stops delivering frames for about 10 seconds
  without an end-of-stream signal, is stopped by the liveness watchdog. The
  grant is cleared and the next request opens a fresh dialog; the application
  does not need a restart.
- The settings action consumes the runtime's structured capture result
  (`Started`, `StartedWithToken`, `AlreadyActive`, or an error), so it reports
  a specific outcome instead of assuming that a queued command opened a dialog.
- If the token is rejected, `CaptureError::RestoreTokenRejected` tells the
  settings UI to clear the stale token and offer an explicit **Grant capture**
  action once. Do not retry the portal in a loop.
- If the portal returns a stream whose mapping id names a different output than
  the configured game monitor, `CaptureError::WrongOutput` stops the session,
  clears the grant, and reports both monitor names. A missing or unknown
  mapping falls back to size calibration.
- `CaptureError::PermissionDenied` means the dialog was dismissed; capture
  stays stopped until the user asks again.

A restore token is an opportunistic grant, not a guarantee. The portal may
reject it after a compositor update, a monitor change, or an application
identity change, and KDE may still show a dialog. The stream size must always
be read from each `Start` response; never persist the old geometry.

## Region selection and persistence

The user selects a base rectangle and optional edge-attached cutouts directly
on the live game monitor with the fullscreen picker. The base is stored in the
config as `[region] x/y/w/h` normalized to `0..=1`, and cutouts are stored as
optional `[[region.cutouts]]` entries with the same normalized coordinates.
Both survive restarts, resolution changes, and scale changes.

A cutout must lie inside the base rectangle, share a non-zero-length segment
with at least one base edge, and leave some of the base unmasked. Corner cutouts
are allowed. Overlapping cutouts are accepted and mask as the union of their
areas; a new cutout that fully contains an existing one replaces it. The picker
clips a Shift+drag to the base and rejects invalid cutouts with an explanation. The base minimum is 32x16 px in the capture stream when capture is
active, otherwise 32x16 physical output pixels; smaller or out-of-bounds
rectangles are rejected with an explanation and the previous region is kept.
Selecting a region does not require capture permission or a portal session.

```toml
[region]
x = 0.20
y = 0.20
w = 0.60
h = 0.40

[[region.cutouts]]
x = 0.20
y = 0.20
w = 0.20
h = 0.10
```

`[capture] output` pins the game monitor by connector name. It selects the
picker's target output and resolves same-sized outputs during calibration. When
it is unset, calibration falls back to the portal mapping id; before capture the
picker uses the only enabled output and refuses to guess when several monitors
are connected.

The saved region belongs to the active game profile; selecting another profile
applies that profile's region immediately. The profile's `[overlay]`
positioning also applies immediately. `[capture] output` remains global.
The portal chooses the captured monitor, so a game moved to another monitor
needs a new grant even when a profile is configured. Changing the explicit
connector clears the old grant and stops the current stream; the next request
opens the system dialog for the new monitor.

The same fractions are applied to:

- the capture buffer, for cropping (`crop_region`); every cutout is mapped to
  pixels and filled with transparent black before OCR, while the cropped frame
  keeps the base rectangle's dimensions;
- the logical output geometry, for overlay placement (`logical_rect`); cutouts
  do not move the overlay, which uses the base rectangle as a conservative
  bounding box.

This is why the overlay stays adjacent to the captured content even when the
buffer and logical sizes differ. Masked pixels also stop contributing to change
detection, so a fixed HUD element inside a cutout cannot keep a frame active.

## Coordinate mapping and scaling

`mapping::calibrate` matches the portal stream to an output:

1. the portal's `mapping_id` (the connector name, e.g. `HDMI-A-1`) when the
   portal reports one;
2. otherwise a unique output whose `logical size x scale factor` matches the
   stream size within 2 px;
3. among several matches, the configured output, then the primary output;
4. otherwise `CalibrationError::UnmatchedOutput` or `AmbiguousOutput`.

For a calibrated mapping:

- `stream_rect(region)` gives the crop in buffer pixels;
- `logical_rect(region)` gives the overlay area in logical output pixels;
- `map_stream_rect(rect)` converts an arbitrary buffer rectangle to logical
  pixels.

Fractional scaling rounds `wl_output` logical dimensions to whole pixels, so
the scaled crop and the direct fractional rectangle can differ by 1 px. The
overlay always uses the direct logical rectangle. Adjacent placement validates
non-overlap against it; `overlay` and `manual` positions may cover it only after
KWin confirms that the overlay surface is excluded from ScreenCast. If
calibration fails, the overlay must stay hidden and the status must report a
calibration error; capture continues for diagnostics.

Tested scale cases (unit tests): 100% (2560x1440 logical / 2560x1440 stream),
150% (1707x960 logical / 2560x1440 stream), and 200% (1280x720 logical /
2560x1440 stream). A manual 150/200% alignment check requires changing the
session scale and is still pending; the reference session is 100%.

## Sampling and backpressure

- Sampling is capped at 1-10 fps, default 4, with `videorate`.
- Frames are published into a latest-value slot, never a queue. A slow
  consumer misses intermediate frames; at most one frame is retained.
- `gst-launch-1.0` must receive the pipeline as separate argv tokens. Passing
  the whole pipeline as one argument is a syntax error.
- Pipeline shape:

```text
pipewiresrc fd=<fd> target-object=<serial> on-disconnect=eos
  ! videorate
  ! video/x-raw,framerate=<fps>/1
  ! videoconvert
  ! video/x-raw,format=RGBA,width=<stream-width>,height=<stream-height>
  ! fdsink fd=1 sync=false
```

`target-object` uses the PipeWire serial, which is not reused; `path=<node id>`
also works for the lifetime of one stream but is less safe across reconnects.

## Lifecycle and reconnect

- `on-disconnect=eos` turns portal-session closure and monitor disconnection
  into GStreamer EOS, so the reader thread ends and the frame source reports
  `is_ended() = true` with a reason.
- The pipeline receives `SourceEnded`, hides the overlay, stops OCR and
  translation generation, and reports `Error { stage: Capture }`.
- The capture backend can be started again after `stop`. A reconnect creates a
  new portal session; the stored token usually suppresses the dialog, but the
  portal may ask again after a revocation or identity change. A monitor change
  clears the token first, so the reconnect always asks for the new monitor.
- Every attempt opens its own D-Bus connection and ScreenCast proxy. A previous
  portal thread therefore cannot leave a stale process-global connection for
  the next attempt. Connection creation, proxy setup, and `CreateSession` are
  bounded by 10 seconds and observe cancellation, so an unresponsive setup is
  reported and a later reconnect can start without restarting the application.
- `FrameSource::ended_reason()` carries a human-readable cause when known
  (`capture stream from HDMI-A-1 ended`, `capture stopped`, or a
  GStreamer/reader error). The captured output name comes from the portal
  mapping id, so a lost stream names the monitor.

There is no automatic dialog loop. Reconnection is user-initiated from the
settings/tray surface.

## CPU budget

Frame delivery must stay cheap at the default 4 fps. The measured synthetic
baseline on the reference machine (2560x1440, scale 1, GStreamer 1.28.9,
`videotestsrc -> videorate 4/1 -> videoconvert RGBA -> fdsink`) is:

- user 0.14 s + system 0.02 s over 12 s wall clock, about **1.3% of one
  core**;
- peak RSS of the GStreamer child: about 40 MB.

The live portal session adds compositor capture and PipeWire decode. The idle
CPU check is recorded here after the first granted session; it is part of task
9.1. The app's reader adds one RGBA copy per frame (about 14 MB at 1440p) and
retains at most one frame, so memory does not grow with time.

## Diagnostics

- `overglot` logs the backend name and capture errors through `tracing`.
- If KWin reports `Stream error: target not found` immediately after Start,
  check whether the monitor still exists at the kernel level:

  ```sh
  cat /sys/class/drm/card1-DP-1/status   # connected / disconnected
  kscreen-doctor -o
  journalctl --user --since '5 minutes ago' | grep -i 'DP-1\|hotplug'
  ```

  A `disconnected` connector (or one that flips on and off) cannot be
  screencast by any portal client. Reseat the cable, try another port/cable,
  or move the game to a stable monitor. Overglot clears the failed state and
  lets the user retry, but cannot capture an output the compositor no longer
  sees.
- `overglot pick-region` opens the fullscreen picker without starting capture,
  so the layer-shell and selection path can be checked independently of the
  portal stream.
- `overglot capture` asks a running instance to start capture; useful when the
  settings window is closed.
- GStreamer's own warnings go to stderr.
- A failed `gst-launch-1.0` start is reported as a backend error; the portal
  session is closed immediately.
- Capture stops cleanly on quit: the child is killed and reaped, the reader
  thread is joined, and the portal session is closed.

## Verification

Unit and integration coverage:

- `crates/overglot-capture/tests/latest.rs`: newest frame wins, synthetic load
  keeps no backlog, end flag and reason are sticky.
- `crates/overglot-capture/tests/crop.rs`: normalized crop, pixel order,
  invalid region.
- `crates/overglot-capture/tests/mapping.rs`: 100/150/200% scale, mapping id,
  ambiguity, unmatched output, resolution change, and configured-monitor
  validation for matching, mismatched, missing, and unknown mappings.
- `crates/overglot-capture/src/gst.rs`: mid-frame EOF, read errors, inherited
  fd.
- `crates/overglot-capture/tests/process.rs`: real `gst-launch-1.0`
  `videotestsrc` delivery and stop.
- `crates/overglot-capture/src/portal.rs`: start/stop, drop cleanup, reconnect,
  spawn failure, end reasons, response-error mapping, token deadlines, and
  stale-grant timeout classification.
- `crates/overglot-capture/tests/portal_live.rs`: ignored real-portal test;
  writes `/tmp/overglot-live-full.ppm` and `/tmp/overglot-live-crop.ppm`.
