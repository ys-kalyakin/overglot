# Target Environment Record

Captured on 2026-11-26 during the initial spike phase. This is the reference
machine for every "verify on KDE" task in `add-kde-subtitle-overlay`.

## Session and compositor

| Item | Observed value |
|---|---|
| Distribution | Fedora Linux 45 (KDE Plasma Desktop Edition) |
| Kernel | `7.3.4-300.fc45.x86_64` |
| Session type | Wayland (`XDG_SESSION_TYPE=wayland`, `WAYLAND_DISPLAY=wayland-1`) |
| Desktop | KDE Plasma 6.8.3 (`XDG_CURRENT_DESKTOP=KDE`, `KDE_SESSION_VERSION=6`) |
| Plasma | `plasmashell 6.8.3` |
| KWin | `kwin 6.8.3` |
| Login session | logind session 2, Type=wayland, Desktop=KDE, Active=yes |
| `zwlr_layer_shell_v1` | present, version **5** (global name 62) |
| `wp_fractional_scale_manager_v1` | present, version **1** |
| `wp_viewporter` | present (required to apply fractional scale below the integer buffer scale) |
| `zkde_screencast_unstable_v1` | present, version **6** (KDE-specific alternative, unused by this project) |

`wayland-info` reported 68 globals in total.

### Outputs

| Output | Connector | Position | Logical size | Scale | Mode | Transform |
|---|---|---|---|---|---|---|
| 1 (only) | `HDMI-A-1` (LG ULTRAGEAR) | 0,0 | 2560x1440 | 1 | 2560x1440 @ 99.946 Hz | normal |

Single monitor, integer scale 1. Fractional-scale and multi-monitor checks need
an explicit scale change or a second output; record those separately when
performed.

## Desktop portals

| Item | Observed value |
|---|---|
| Portal frontend | `xdg-desktop-portal 1.22.1` |
| KDE portal backend | `xdg-desktop-portal-kde 6.8.3` |
| `org.freedesktop.portal.ScreenCast` version | **6** |
| `AvailableSourceTypes` | **7** = monitor (1) + window (2) + virtual (4) |
| `AvailableCursorModes` | **7** = hidden (1) + embedded (2) + metadata (4) |
| Restore token / persistence | supported by protocol v6; behavior verified in `portal-capture.md` |

The portal service is reachable on the session bus at
`org.freedesktop.portal.Desktop` / `/org/freedesktop/portal/desktop`.

## Capture stack

| Item | Observed value |
|---|---|
| PipeWire daemon | `1.6.11` (libpipewire 1.6.11) |
| PipeWire session manager | WirePlumber via Fedora defaults |
| GStreamer core | `1.28.9` |
| `gstreamer1-plugins-base` | `1.28.9` |
| `gstreamer1-plugins-good` | `1.28.9` |
| `gstreamer1-plugin-libav` | `1.28.9` |
| `pipewiresrc` | available (`/usr/lib64/gstreamer-1.0/libgstpipewire.so`, 1.6.11) |
| `videorate`, `videoconvert`, `appsink` | available |
| GPU | AMD Radeon RX 9070 XT (RADV GFX1201, Mesa 26.2.7) |
| CPU | AMD Ryzen 7 5700X3D, 16 threads |
| RAM | 31 GiB |

## Build toolchain

| Item | Observed value |
|---|---|
| Rust | `rustc 1.100.0 (0ef1bc386 2026-11-09)` |
| Cargo | `cargo 1.100.0 (3acc79c0b 2026-11-05)` |
| cmake | 4.3.0 |
| Fontconfig dev headers | present |
| CJK fonts | Noto Serif CJK JP, Noto Sans Mono CJK JP, Droid Sans Japanese |
| Cyrillic fonts | Inter, JetBrains Mono NF, DejaVu family |

Build dependencies **not yet installed** at the time of this record (needed for
the capture/GStreamer crates and C Wayland headers if we use them):

- `gstreamer1-devel`, `pipewire-devel`, `libwayland-client-devel`, `clang`

The pure-Rust `wayland-client` stack can build through its `dlopen` path, so the
overlay spike does not need the Wayland C headers. The GStreamer Rust bindings
do require `gstreamer1-devel` at build time.

## Other observations

- `DEEPSEEK_API_KEY` is **not set** in the agent shell; task 1.5 needs a key or a
  user-provided credential.
- `ydotool` and `spectacle` are installed; `wtype`, `xdotool`, and `grim` are not.
- Passwordless sudo is **not** available; installing packages requires the user.
- Display server also exposes XWayland (`DISPLAY=:0`), but the project targets
  the Wayland session only.
