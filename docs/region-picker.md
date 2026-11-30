# On-screen region picker

The region picker chooses the subtitle rectangle directly on the game monitor.
It dims the live game, leaves the selected area bright, and stores the rectangle
as fractions of the output. It can also exclude edge-attached rectangular
cutouts, so fixed HUD elements inside the selected area are ignored by OCR. It
does **not** need an active capture session, the portal permission dialog, a
captured frame, or a screenshot. The confirmed rectangle and its cutouts are
stored in the active game profile.

## Opening the picker

- **Settings / first run** — press **Выбрать на экране…** in the
  [Subtitle region](settings.md#region-picker) section or the region step of
  the first-run checklist.
- **Tray** — choose **Select subtitle region…**.
- **Command line** — run `overglot pick-region` (see
  [commands](settings.md#commands)). If an instance is already running, the
  request is forwarded to it; otherwise the command opens the picker itself.
  A forwarded command reports delivery only; the result is applied in the
  running instance and shown in its settings window or log.

Only one picker can be open per application process. A second request while
the picker is visible is ignored.

## Controls

| Action | Result |
|---|---|
| Press and drag with the left button | Draws a new draft rectangle and clears its cutouts |
| Shift + left drag | Adds an edge-attached cutout to the draft; when no draft exists, starts from the saved region |
| Enter or keypad Enter | Confirms the draft |
| Double-click | Confirms the draft |
| Esc | Cancels and keeps the saved region |
| Right-click | Cancels and keeps the saved region |

The saved region is outlined in white. The draft is outlined in yellow and the
area inside it is undimmed, so the subtitle text is visible while positioning
the rectangle. Cutouts are dimmed again and outlined in red. A click without
dragging does not create a region. Confirming without a draft, or confirming a
rectangle below the minimum size, keeps the picker open and shows an explanation
in the banner.

A cutout must lie inside the base rectangle and share part of at least one base
edge. A Shift+drag that extends past the base is clipped to it; a rectangle that
touches no edge is rejected with a message. Overlapping cutouts are accepted and
mask as the union of their areas; a new cutout that fully contains an existing
one replaces it instead of being stored twice. Cutouts cannot cover the whole
base. They may touch at a corner and may leave a thin or disconnected remainder,
so check the preview before confirming. Drawing a new base rectangle clears all cutouts; there is no
separate per-cutout deletion. Confirm saves the rectangle with its cutouts, while
cancel keeps the previous rectangle and cutouts.

The base rectangle must be at least **32x16 pixels in the capture stream** when
capture geometry is known, otherwise **32x16 physical output pixels**. Cutouts
do not change that base minimum. The rectangle and cutouts are clamped to the
output and stored as normalized `x/y/w/h`, so resolution and scale changes do not
invalidate them.

## Target monitor

The picker opens on one output:

1. the game monitor from `[capture] output`, when set;
2. the output matched to the active capture stream;
3. the only enabled output, when there is exactly one;
4. otherwise the picker refuses to guess and asks you to choose the game
   monitor in settings.

If the configured monitor is disconnected, the picker reports that connector
and keeps the saved region. With several monitors, choose the game monitor in
settings first; the picker never opens on an arbitrary screen.

## While the picker is open

- The dialogue overlay is hidden.
- Captured frames are not sent to OCR or translation.
- The picker takes pointer and keyboard input over the game monitor; the game
  does not receive those clicks or keys.
- The game can lose keyboard focus while the picker is modal. Closing the
  picker releases keyboard interactivity so the game can regain focus.
- When the picker closes, a dialogue line that is still active becomes visible
  again.

## Failures

On-screen selection requires `zwlr_layer_shell_v1` and a pointer on the seat.
If either is missing, the picker reports an explanatory error and leaves the
saved region unchanged. There is no fallback to a normal window or to an
in-settings preview. A missing target output is reported the same way. If the
compositor closes the picker surface or disconnects the output, the session is
treated as cancelled.

## Manual KDE verification

Run this checklist on the KDE Plasma Wayland target:

1. Start a fullscreen game and open the picker from settings.
2. The game monitor dims; the live game stays visible; no screenshot is taken.
3. Drag the subtitle area: the interior becomes clear and the yellow outline
   follows the pointer.
4. Shift+drag from an edge: the cutout is dimmed and outlined in red.
5. Confirm with Enter: the picker closes, settings shows the saved region, the
   excluded-piece count, and `setup.region_confirmed` becomes true.
6. Reopen: the saved cutouts are visible. Press Esc and right-click in turn; the
   region and cutouts do not change.
7. Reopen, draw a new base rectangle, and double-click: the new region is saved
   with no cutouts.
8. Confirm a tiny rectangle: the picker stays open with the minimum-size
   message. Shift+drag an interior rectangle: it is rejected with an explanation.
9. Open the picker before granting capture permission and from
   `overglot pick-region`; both work without a portal dialog.
10. Choose the tray item; the picker opens on the game monitor.
11. While the picker is open, verify the dialogue overlay is hidden and no new
    subtitle is recognized.
12. Close the picker and verify the game regains keyboard focus and the
    previously active dialogue panel reappears.
13. With several monitors and no configured game monitor, verify the picker
    asks you to choose one instead of opening on a guess.
14. Cancel and verify no picker surface remains on screen.

Related: [settings](settings.md), [usage](usage.md), [capture](capture.md).
