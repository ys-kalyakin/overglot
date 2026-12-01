# Design

## Context

See `proposal.md` — Why. The release workflow already builds one binary on
`ubuntu-24.04` and stages it with `packaging/install.sh`. The staged binary is
98 MB unstripped and links only `libxkbcommon.so.0`, `libgcc_s`, and libc;
EGL/OpenGL are loaded at runtime and capture shells out to the host
`gst-launch-1.0`. The release job currently tars the stage and publishes one
asset plus `SHA256SUMS`.

## Goals / Non-Goals

**Goals:**

- Add a directly executable release asset from the same build as the archive.
- Keep one checksum file covering every downloadable asset.
- Document the two paths without changing application behavior.

**Non-Goals:**

- Bundling the runtime (portal, PipeWire, GStreamer, fonts, GL drivers).
- AppImage, Flatpak, or Snap packaging.
- Changing the workspace release profile or local build output.
- Cross-compilation or non-x86_64 targets.

## Decisions

### Raw executable over AppImage

AppImage's main value is bundling libraries, but Overglot's hard dependencies are
host services and GStreamer plugins that cannot be bundled usefully. AppImage
would add a FUSE 2 requirement that Ubuntu 24.04 does not satisfy by default and
still needs AppImageLauncher for menu integration. A raw executable removes the
menu claim honestly and has no new runtime.

### Strip the staged copy

Run `strip` on `stage/<stage>/bin/overglot` after `packaging/install.sh`, then
copy that file to `dist/overglot-<version>-x86_64-unknown-linux-gnu` and build
the archive from the same stage. The stage lives outside `dist/` because the
standalone asset reuses the archive's base name and would otherwise collide with
the stage directory. This shrinks both assets (98 MB → about 66 MB) without
changing `[profile.release]` or local release builds. The runner ships binutils,
so no new dependency.

### One checksum file, computed after all copies

Write `SHA256SUMS` after the archive and executable exist, listing both by file
name. Keep the existing `--ignore-missing` verification workflow from the
READMEs. The file itself is not checksummed.

### Keep the Ubuntu 24.04 build host

A Plasma 6.7+ target already implies a recent distribution, so the resulting
glibc 2.39 baseline is acceptable. Ubuntu 22.04 would lower the baseline but
lacks the validated Plasma version and has older packaging tools; moving the
runner is not worth it now. Document the baseline if a user hits it.

### Smoke-test with `--version`

The executable must exit before opening a window, so `--version` works on the
headless runner. Assert the output matches the workspace version before
uploading; this catches a broken or wrongly selected binary.

### Asset naming

Use `overglot-<version>-x86_64-unknown-linux-gnu` (same base as the archive,
without `.tar.gz`). No `.bin` suffix keeps the documented `chmod +x` and
`./overglot-…` flow natural. The two asset names stay distinct.

## Risks / Trade-offs

- [66 MB standalone download] → Document the 23 MB archive as the normal install
  path; the executable is for a quick run.
- [Executable bit is not preserved by download] → Documentation includes
  `chmod +x`.
- [glibc 2.39 baseline] → Document the requirement; if older distributions
  matter later, build on an older runner without changing the workflow shape.
- [`libxkbcommon.so.0` is dynamic] → Every KDE Plasma host provides it; list it
  with the existing runtime packages.
- [Stripping hides release backtraces] → Release users get readable panic
  locations only down to the function; the `profiling` profile keeps line tables
  for maintainers.
