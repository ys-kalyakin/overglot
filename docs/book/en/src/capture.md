# Capture

Overglot captures the game monitor through the XDG Desktop Portal ScreenCast
interface and PipeWire. It never talks to KWin or DRM directly, so screen sharing
goes through the same permission model as other portal applications.

## What capture needs

- KDE Plasma 6.7+ on Wayland.
- `xdg-desktop-portal` and the KDE ScreenCast backend.
- PipeWire 1.x.
- GStreamer 1.24+ with `pipewiresrc`, `videorate`, `videoconvert`, and `fdsink`.
- `gst-launch-1.0` on `PATH`.

Package names for Fedora, Debian/Ubuntu, and Arch are listed in
[Installation](installation.md#requirements). Verify the pieces with:

```sh
gst-launch-1.0 --version
gst-inspect-1.0 pipewiresrc
gst-inspect-1.0 fdsink
```

Overglot runs `gst-launch-1.0` as a child process, so GStreamer development
headers are not needed to build it.

## Permission flow

The first capture request opens the system ScreenCast dialog:

1. Overglot creates a portal session.
2. It selects monitor-only sources, a hidden cursor, one stream, and a persistent
   grant that can be revoked explicitly.
3. It starts the session. KDE asks which monitor to share if no valid restore
   token is available.
4. The returned restore token is stored in the global configuration with owner-only
   permissions.

Later launches pass the token back. KDE normally returns a stream without showing
the dialog again.

The permission has these properties:

- Overglot asks for a **monitor**, never a screen area. This is why changing the
  subtitle region does not reopen the dialog.
- The portal's virtual-screen mode is not used.
- One capture session lives for the lifetime of the application. Pause stops
  sampling, not the portal session.
- A restore token is opportunistic. It may be rejected after a compositor update,
  a monitor change, an identity change, or a revocation. KDE may still show a
  dialog.
- If a token does not produce a stream within about 30 seconds, the attempt is
  closed, the token is cleared, and the status asks for a new grant.
- A started session that produces no first frame, or stops delivering frames for
  about 10 seconds, is stopped by a liveness watchdog. The grant is cleared so
  the next request opens a fresh dialog instead of hanging.
- An explicit request supersedes a pending start. The old portal attempt is
  cancelled, so a slow or abandoned dialog does not make **Request capture** a
  silent no-op.

Press **Request capture** on the Capture page or run `overglot capture`. The
command reports a specific outcome: started, started with a token, already
active, or an error.

## Choosing the game monitor

**Game monitor** pins the monitor by connector name, for example `DP-1` or
`HDMI-A-1`. The portal chooses the actual captured monitor.

- Selecting a different explicit monitor is a target change: the old stream
  stops, OCR and translation stop, the overlay hides, and the stored token is
  cleared because it belongs to the previous monitor. The next request opens the
  system dialog for the new monitor.
- Selecting the same connector or **Auto** keeps the session.
- If the portal returns a stream for a different output than the configured
  monitor, Overglot rejects it, clears the grant, and reports both monitor names.
- A missing or unknown portal mapping falls back to size-based calibration.

The game monitor is global; the subtitle region is per profile.

## Region and calibration

The subtitle region is selected with the fullscreen [region picker](region-picker.md),
not with the portal. It is stored as fractions of the output and does not require
a capture grant.

After a stream starts, Overglot maps it to an output by connector name when the
portal reports one, otherwise by matching the logical size and scale factor
within 2 pixels. If several outputs match, the configured monitor wins, then the
primary output. If no unique match exists, calibration fails and the overlay
stays hidden while capture continues for diagnostics.

Tested scale cases are 100%, 150%, and 200%. Fractional scaling can differ by one
pixel between the scaled crop and the logical overlay rectangle; placement uses
the logical rectangle. A live 150%/200% alignment check is still pending.

## Sampling and backpressure

Sampling runs at 1–10 frames per second, default 4. Frames go into a
latest-value slot, never an unbounded queue: a slow consumer misses intermediate
frames, and at most one frame is retained. Memory does not grow with time.

The default 4 fps keeps capture cheap. The synthetic baseline on the reference
machine (2560×1440, GStreamer 1.28.9) uses about 1.3% of one core and peaks at
about 40 MB for the GStreamer child. The live portal session adds compositor
capture and PipeWire decode; a live idle measurement is still pending.

Changing FPS restarts the GStreamer child at the new rate while keeping the
portal session. Changing the region resets the pipeline immediately.

## When the stream ends

`on-disconnect=eos` turns portal closure and monitor disconnection into an end of
stream. Overglot hides the overlay, stops OCR and translation, and reports a
capture error naming the output when known.

Overglot then tries a bounded automatic reconnect with the saved portal token:
up to three attempts, after 1, 3, and 5 seconds. Automatic reconnects never open
a permission dialog. If the token is rejected, times out, targets the wrong
monitor, or all attempts fail, Overglot clears the grant and asks for capture
again from the settings window or `overglot capture`.

- a reconnect creates a new portal session;
- the stored token usually suppresses the dialog;
- the portal may ask again after a revocation or identity change;
- after a monitor change the token was already cleared, so the next request asks
  for the new monitor.

## Troubleshooting

**The dialog does not appear.** Check that the portal and the KDE ScreenCast
backend are installed and running. Press **Request capture** again.

**The dialog was dismissed.** Capture stays stopped until you request it again.
That is not an error loop by design.

**The token was rejected.** Overglot clears the stale token and offers a fresh
grant once. Do not retry in a loop.

**KWin reports “Stream error: target not found”.** Check whether the monitor still
exists at the kernel level:

```sh
cat /sys/class/drm/card1-DP-1/status
kscreen-doctor -o
journalctl --user --since '5 minutes ago' | grep -i 'DP-1\|hotplug'
```

A `disconnected` or flapping connector cannot be captured by any portal client.
Reseat the cable, try another port, or move the game to a stable monitor.

**The wrong monitor is shared.** Set **Game monitor** explicitly. The portal
decides the stream; Overglot rejects a clear mismatch but cannot change the
portal's choice.

**The overlay is invisible although capture works.** See
[Overlay](overlay.md) for placement, calibration, and KWin exclusion.

## Privacy

Frames are processed locally. Only recognized text is sent to the configured
translation provider. See [Privacy](privacy.md) for the complete data flow.
