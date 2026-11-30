# Region picker

The region picker chooses the subtitle rectangle directly on the game monitor.
It dims the live game, keeps the selected area bright, and stores the rectangle
as fractions of the output. It can also mask fixed HUD elements with edge-attached
cutouts.

The picker does **not** need capture permission, a portal dialog, a captured
frame, or a screenshot. The region is saved in the active game profile.

## Opening the picker

- **Settings / first run** — press **Select on screen…** in the **Subtitle
  region** section or in the setup checklist.
- **Tray** — choose **Select subtitle region…**.
- **Command line** — run `overglot pick-region`. If an instance is already
  running, the request is forwarded to it; otherwise the command opens the
  picker itself.

Only one picker can be open per process. A second request while the picker is
visible is ignored.

## Controls

| Action | Result |
|---|---|
| Press and drag with the left button | Draws a new draft and clears its cutouts |
| Shift + left drag | Adds an edge-attached cutout to the draft; with no draft, starts from the saved region |
| Enter or keypad Enter | Confirms the draft |
| Double-click | Confirms the draft |
| Esc | Cancels and keeps the saved region |
| Right-click | Cancels and keeps the saved region |

The saved region is outlined in white. The draft is yellow and the area inside
it is undimmed, so the subtitle remains visible while you position it. Cutouts
are dimmed again and outlined in red. A click without dragging does not create a
region.

Confirming without a draft, or with a rectangle below the minimum size, keeps
the picker open and shows an explanation in the banner.

## Cutouts

A cutout must:

- lie inside the base rectangle;
- share a non-zero-length segment with at least one base edge;
- leave some of the base unmasked.

Corner cutouts are allowed. A Shift+drag that extends past the base is clipped.
Overlapping cutouts are accepted and mask as the union of their areas; a new
cutout that fully contains an existing one replaces it. There is no separate
per-cutout deletion: draw a new base rectangle to clear all cutouts.

Cutouts may leave a thin or disconnected remainder, so check the preview before
confirming. The base must be at least **32×16 pixels in the capture stream** when
capture geometry is known, otherwise **32×16 physical output pixels**. Cutouts do
not change that minimum.

The region and cutouts are stored as normalized `x/y/w/h` values, so resolution
and scale changes do not invalidate them. They are applied immediately after
confirmation: the pipeline resets, the overlay is recreated, and OCR continues
with the new crop.

## Target monitor

The picker opens on one output, in this order:

1. the game monitor from `[capture] output`, when set;
2. the output matched to the active capture stream;
3. the only enabled output, when exactly one is connected;
4. otherwise it refuses to guess and asks you to choose the game monitor in
   settings.

If the configured monitor is disconnected, the picker reports the connector and
keeps the saved region. With several monitors, set **Game monitor** first; the
picker never opens on an arbitrary screen.

## While the picker is open

- The dialogue overlay is hidden.
- Captured frames are not sent to OCR or translation.
- The picker takes pointer and keyboard input over the game monitor; the game
  does not receive those clicks or keys.
- The game may lose keyboard focus while the picker is modal. Closing the picker
  releases keyboard interactivity so the game can regain focus.
- When the picker closes, a still-active dialogue line becomes visible again.

The picker is mutually exclusive with the history reader and the overlay
positioning session.

## Failures

On-screen selection requires `zwlr_layer_shell_v1` and a pointer on the seat. If
either is missing, the picker reports an error and leaves the saved region
unchanged. There is no fallback to a normal window or to a preview inside
settings. A missing target output is reported the same way. If the compositor
closes the picker surface or disconnects the output, the session is treated as
cancelled.

## Relationship to capture

Selecting a region does not start capture or open a portal dialog. Capture still
needs its own permission, and the portal decides which monitor is shared. Moving
the game to another monitor requires a new grant even when the profile already
has a region. See [Capture](capture.md) for the permission flow.

## Checking the result

After saving, the Capture page shows the region fractions, the number of
excluded cutouts, and whether the region is confirmed. Reopen the picker to see
the saved base and cutouts. If a cutout hides part of the subtitle, draw a new
base or adjust the cutout and confirm again.
