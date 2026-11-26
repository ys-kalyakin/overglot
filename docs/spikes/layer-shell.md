# Layer-shell overlay spike

**Verdict: GO.** A `zwlr_layer_shell_v1` surface on the `overlay` layer renders
above a fullscreen `xdg_toplevel`, and an empty input region lets pointer input
pass through to the window below.

## What was built

`spikes/layer-shell-overlay/` contains two minimal clients built on
`smithay-client-toolkit 0.21.1`:

- `src/bin/fullscreen.rs` — an `xdg_toplevel` that requests fullscreen, paints
  white, and logs pointer events.
- `src/bin/overlay.rs` — creates a 1000x120 surface on the `overlay` layer,
  anchored top-left with a top margin of 80 px and a left margin of 780 px,
  sets `KeyboardInteractivity::None`, `exclusive_zone = -1`, and installs an
  **empty input region** before mapping. It paints opaque green.

Environment: see `environment.md` (KDE Plasma 6.8.3, KWin 6.8.3, Wayland,
single 2560x1440 output at scale 1, `zwlr_layer_shell_v1` version 5).

## Commands

```sh
cd spikes/layer-shell-overlay
cargo build
./target/debug/fullscreen > /tmp/spike-fullscreen.log 2>&1 &
./target/debug/overlay   > /tmp/spike-overlay.log 2>&1 &
spectacle -b -n -f -o /tmp/spike-layer2.png
```

Pointer injection used `ydotool` (relative movement; absolute movement is
affected by pointer acceleration on this machine).

## Evidence

### 1. Overlay above a fullscreen window

The screenshot `layer-shell-spike.png` shows the green strip at
x=780..1780, y=80..200 over an otherwise white screen:

```
(1280, 140) -> (0, 255, 0)     # inside the strip
(800,  90)  -> (0, 255, 0)     # inside the strip
(1770, 190) -> (0, 255, 0)     # inside the strip
(1280, 400) -> (255, 255, 255) # fullscreen client below
(100,  100) -> (255, 255, 255) # fullscreen client below
```

The white background comes from a separate fullscreen client, so this is not
the overlay drawing its own background.

Overlay log:

```
output: name=Some("HDMI-A-1") make="LG Electronics" model="LG ULTRAGEAR" logical=Some((2560, 1440)) scale=1
layer surface created (overlay layer, empty input region)
configure size=(1000, 120)
drew 1000x120 green strip
```

### 2. Click-through

After moving the pointer to **(1452, 92)** — inside the green strip — the
fullscreen client received the button press and release at that position. The
layer surface received no input and the game-like client kept pointer focus:

```
POINTER motion @ (1452.44140625, 92.34375)
POINTER PRESS 110 @ (1452.44140625, 92.34375)
POINTER release 110 @ (1452.44140625, 92.34375)
```

(`110` is `BTN_LEFT`.) No `POINTER leave` occurred when the cursor crossed from
the fullscreen client onto the strip, confirming the empty input region is
honored by KWin for layer surfaces.

Full logs: `layer-shell-fullscreen.log`, `layer-shell-overlay.log`.

## Cleanup

Killing both clients removed the strip immediately; no orphan surface remained.
The overlay client exits from `LayerShellHandler::closed` if KWin closes the
surface.

## Notes and limits

- Keyboard interactivity was `none`; the strip never took keyboard focus.
- The surface was sized to the strip, not the full output.
- Only scale 1 and a single output were tested here. Fractional-scale and
  multi-output placement remain for task 6.5.
- The spike uses software `wl_shm` buffers. The production overlay will use
  `cosmic-text` + `tiny-skia` into the same kind of buffer.
- `Layer::Overlay` works above a fullscreen `xdg_toplevel` on KWin 6.8.3.

## Go/no-go

**GO.** The design assumption holds on the target machine. No design revision is
needed before continuing.
