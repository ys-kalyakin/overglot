# KWin capture exclusion spike

**Verdict: GO.** KWin 6.8 scripting can mark a layer-shell surface with
`excludeFromCapture`, the property is writable, and an excluded panel does not
appear in a Spectacle screenshot. ScreenCast uses the same KWin window flag.

## What was tested

1. KWin's scripting API sees layer-shell surfaces as `Window` objects and
   reports the owning process id.
2. Setting `win.excludeFromCapture = true` on a layer-shell surface changes the
   property from `false` to `true`.
3. A fullscreen overlay drawn by `overglot-overlay` is announced to the KWin
   script, marked, and reported back to the app before its first visible draw.
4. A green panel drawn at a known position contributes zero green pixels to a
   full-desktop Spectacle screenshot while `excludeFromCapture` is active.

## KWin visibility probe

A debug KWin script called a Python D-Bus service for every window:

```js
function report(win) {
    if (!win) return;
    var before = win.excludeFromCapture;
    win.excludeFromCapture = true;
    callDBus("org.overglot.Debug", "/", "org.overglot.Debug", "Report",
        win.pid, win.caption + "|layer=" + win.layer + "|before=" + before +
        "|after=" + win.excludeFromCapture);
}
workspace.stackingOrder.forEach(report);
workspace.windowAdded.connect(report);
```

An `overlay-demo` surface produced:

```
165783 |layer=9|type=0|before=false|after=true
```

`layer=9` is KWin's overlay layer; the pid is the process that owns the
Wayland connection. The property changes to `true`.

## App-level live tests

The tests are ignored by default because they need a live KWin session:

```sh
cargo test -p overglot-app --lib \
  live_kwin_script_loads_and_reports_ready -- --ignored
cargo test -p overglot-app --lib \
  live_kwin_marks_a_layer_shell_surface_as_excluded -- --ignored
cargo test -p overglot-app --lib \
  live_kwin_exclusion_keeps_the_panel_out_of_a_screenshot -- --ignored
```

The second test creates a real layer-shell overlay, requires capture exclusion,
and waits for the KWin callback. It passes. The runtime's complete
start/wait/cancel path is covered separately by
`cargo test -p overglot-app --lib live_runtime_starts_and_cancels_the_positioner
-- --ignored`.

The third test draws a solid green panel at `(100, 100)` with a 400 px wide
background, takes a full-desktop screenshot with:

```sh
spectacle -b -n -f -o /tmp/overglot-exclusion-shot.png
```

and counts pure-green pixels with Pillow. The screenshot was 5120x1440; the
count was `0` while the panel was visible and excluded. Without exclusion the
panel would contribute roughly 16,000 green pixels. The test passes.

## Notes and limits

- The KWin script marks every window with the app process id. The runtime
  process only creates overlay, picker, and positioner surfaces; the settings
  window is a separate process. Standalone positioning starts its own bridge
  for the settings process.
- KWin does not announce the layer-shell window until it has a mapped buffer.
  The overlay therefore attaches a fully transparent buffer after the
  layer-shell configure event while the gate is closed. The script marks that
  window, and the first visible panel is drawn only after the app receives the
  report.
- The screenshot plugin and ScreenCast both consume KWin's
  `excludeFromCapture` flag. The screenshot test is a deterministic proxy for a
  portal OCR frame; a manual portal-capture check can be added when a portal
  grant is available.
- The debug service and temporary scripts used for the probe are not part of
  the application. The production bridge writes a per-process script under
  `$XDG_RUNTIME_DIR/overglot/`, exports a per-process callback service, and
  unloads both on stop.
