# Portal capture spike

**Verdict: GO.** XDG Desktop Portal ScreenCast v6 on KDE Plasma 6.8.3 returns a
usable PipeWire stream, and GStreamer consumes it when the portal fd is inherited
and the target object is selected. Frames and cropped sub-regions were saved and
verified.

The portal dialog is intrusive and was used only for this spike. It is not part
of normal pipeline operation.

## Implementation

`spikes/portal-capture/` is a small Rust program:

- `ashpd 0.14.3` (`screencast` feature) creates the session and talks to
  `org.freedesktop.portal.ScreenCast`.
- `gst-launch-1.0` (GStreamer 1.28.9) consumes the PipeWire fd in a child
  process for this spike. The production backend will use the GStreamer Rust
  bindings and `appsink`.

Flow (all calls on the session bus):

```
CreateSession
  -> SelectSources { types: MONITOR, multiple: false,
                     cursor_mode: HIDDEN, persist_mode: Application }
  -> Start                          (system dialog on first use)
  -> Streams { pipewire node id, serial, size, position, mapping, restore token }
  -> OpenPipeWireRemote             (returns the PipeWire fd)
```

The fd is duplicated into the GStreamer child at fd 3 (`dup2` clears
`FD_CLOEXEC`). The spike computes a crop from normalized coordinates
(0.15, 0.78, 0.70 x 0.16) and saves both the full stream frame and the crop at
1 fps.

Critical detail: `gst-launch-1.0` must receive the pipeline as separate argv
tokens. Passing the whole pipeline as one quoted argument fails with
`syntax error`. The Rust GStreamer bindings are not affected by this.

## Observed stream geometry

| Selection | Node | Serial | Stream size | Position | Mapping | Source type |
|---|---|---|---|---|---|---|
| Monitor (HDMI-A-1) | 189 | 13262 | **2560x1440** | (0, 0) | `HDMI-A-1` | monitor (1) |
| Screen area (region picker) | 113 | 13434 | **1871x322** | none | none | monitor (1) |

With scale 1, the monitor stream size equals the logical output size. The
screen-area stream size is the selected rectangle in output pixels.

### Frame captures

Monitor run (`docs/spikes/portal-logs/monitor-capture.log`):

```
stream node_id=189 serial=Some(13262) size=(2560, 1440) position=Some((0, 0))
  source=Some(SourceType(1)) mapping=Some("HDMI-A-1")
pipewire remote fd opened: 11
pipeline: pipewiresrc fd=3 target-object=13262 ! videorate ! video/x-raw,framerate=1/1
          ! videoconvert ! video/x-raw,format=RGB ! tee name=t
          t. ! queue ! pngenc ! multifilesink location=/tmp/portal-full-%02d.png
          t. ! queue ! videocrop left=384 top=1123 right=384 bottom=87
             ! pngenc ! multifilesink location=/tmp/portal-crop-%02d.png
gst-launch status: exit status: 124   # expected: killed by the 10 s timeout
portal-full-00.png: 400375 bytes
portal-crop-00.png: 30357 bytes
```

10 full frames (2560x1440) and 10 cropped frames (1792x230) were written at
1 fps. The crop was compared against the corresponding rectangle of the full
frame: **max pixel difference 0, mean 0** — the crop is exact, not scaled or
offset.

Screen-area run (`docs/spikes/portal-logs/area-capture.log`):

```
stream node_id=113 serial=Some(13434) size=(1871, 322)
pipeline: pipewiresrc fd=3 target-object=13434 ... videocrop left=281 top=251 right=280 bottom=19
gst-launch status: exit status: 124
portal-full-00.png: 793403 bytes
portal-crop-00.png: 83257 bytes
```

The frame was the bottom of the game view containing the location banner
("ATLANTIC QUAYS"); the crop exactly matched the full frame's lower 16% region
(max diff 0). Thumbnails are in `docs/spikes/portal-samples/`.

Both `target-object=<pipewire serial>` and `path=<node id>` worked when passed as
separate tokens. Prefer `target-object` with `Stream::pipewire_serial()`: the
serial is never reused and is the documented way to avoid grabbing the wrong
node after hotplug/resume. The `path` node id is valid for the lifetime of the
stream.

## Restore token behaviour

- `PersistMode::Application` returned a restore token on the first successful
  Start.
- A subsequent run with `set_restore_token(...)` **skipped the system dialog**
  and returned a stream directly (see `restore-token-1.log`, `restore-token-2.log`).
- The restored stream is not guaranteed to have identical geometry. Restoring a
  screen-area selection returned 1914x399, then 1858x366, then 2258x324 across
  runs. Always read `Stream::size()` for each session; never persist and reuse
  the size.
- One restore attempt returned `Response(Cancelled)` after the portal's state had
  referenced a virtual screen that no longer existed. Treat a failed restore as
  "ask the user again", not as a fatal error, and clear the stale token.
- The KDE portal emits `target not found` / QML `pickedResolution` errors in its
  journal even around otherwise working captures. Do not use portal logs alone
  as a success signal; verify frames.

## Scale behaviour

Only scale 1 was tested. At scale 1 the stream buffer is 2560x1440 and matches
the logical output. Fractional scaling was **not** tested because changing the
user's session scale was out of scope for this spike; it remains a check for
tasks 3.4 and 6.5. The design keeps regions normalized so the stream buffer and
logical output can differ.

## Permission and lifecycle notes

- Cancelling the dialog surfaces as `Response(Cancelled)`; no frames arrive and
  capture must stay stopped.
- The KDE portal's **virtual screen** option creates a real extra `DP-1` output.
  It is not suitable as the default. The user explicitly asked to use a screen
  area and not to disable monitors; do not select the virtual-screen option and
  never disable outputs as part of a test.
- The first captured frame can still contain the portal dialog while it closes.
  The production pipeline should ignore frames until the capture session reports
  active and the dialog is gone, or simply rely on OCR finding no subtitle in
  those first frames.
- The portal runs OCR-invisible: no image leaves the machine in this spike.

## Cleanup

All test sessions were closed and the spike process exited. The portal's extra
`DP-1` output was re-enabled after the test. No portal dialog is left open.

## Go/no-go

**GO.** Portal capture works on the target environment. Use `ashpd` for the
session, inherit the PipeWire fd, target the PipeWire serial, and consume frames
with GStreamer. Restore tokens are opportunistic: use them, but fall back to a
new consent dialog when they fail.
