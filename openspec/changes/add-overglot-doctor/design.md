# Design

## Context

See `proposal.md` for the motivation and the `environment-diagnostics` delta for
the behavior contract. Existing modules already expose most of the needed
information:

- `backends::probe_environment()` derives the session and compositor.
- `overglot_overlay::output::query_outputs()` enumerates outputs.
- `overglot_overlay::layout::font_families()` lists installed families.
- `overglot_ocr::models::{ModelManager, ModelManifest}` verifies OCR files.
- `overglot_ocr::lexicon_install::LexiconInstaller` verifies the dictionary.
- `overglot_settings::SettingsController` parses the config and reports setup
  facts.
- `kwin::KwinCaptureExclusion::probe()` reports exclusion availability.

The doctor must not start the runtime or reuse mutable runtime state, so it
needs a small read-only composition layer.

## Goals / Non-Goals

**Goals:**

- Give one deterministic command that explains whether the current machine can
  run capture, OCR, translation, and the selected overlay.
- Reuse existing probes and keep the output short enough to paste into a bug
  report.
- Make every check independently testable without KDE, PipeWire, or the network.

**Non-Goals:**

- No automatic repair, package installation, model download, or capture start.
- No JSON/API output in this change.
- No claim that a stored portal token or translation key is valid; only presence
  and local readiness can be checked.
- No screenshot or frame capture.

## Decisions

### 1. A separate `doctor` module with a pure report model

Add `crates/overglot-app/src/doctor.rs` with:

- `CheckId` (stable kebab-case identifier), `CheckStatus` (`Ok`, `Warning`,
  `Failure`), `Check` (id, status, message, optional remediation), and
  `DoctorReport` (ordered checks).
- Pure helpers for aggregation and exit codes.
- `run()` to execute the live probes and print the report.

The CLI only dispatches `overglot doctor`; all formatting and status policy live
in the module. This keeps `main.rs` small and makes the output contract testable.

Alternative: print directly from each probe. Rejected because exit-code policy,
ordering, and redaction would be spread across the codebase.

### 2. Inject probes behind a small trait

Define a `Probes` trait (or a struct of boxed closures) with one method per
check. Production uses `LiveProbes`; unit tests use `FakeProbes`. Each probe
returns a `Check` and does not mutate state. This lets tests cover every status
combination without depending on the host session.

Alternative: call the live functions directly and mark all tests `#[ignore]`.
Rejected because the important part - status aggregation, remediation, and
redaction - would be untested in CI.

### 3. Sequential checks with a per-check timeout

Run checks in a fixed order, each through a `run_bounded` helper that executes
the probe on a short-lived thread and waits with `recv_timeout`. A timeout
becomes a warning or failure instead of hanging the command. The doctor process
exits after printing, so a stuck probe thread cannot outlive it meaningfully.

Alternative: one global deadline for all checks. Rejected because it makes the
reported result depend on machine speed and hides which probe hung.

### 4. Reuse existing probes; extract only what is private

- Session: `backends::probe_environment()`.
- Portal: a `zbus` session-bus name-owner check for the portal service, plus the
  KDE ScreenCast backend name when available. This proves reachability, not full
  ScreenCast functionality.
- GStreamer: `gst-launch-1.0 --version` and `gst-inspect-1.0 <plugin>` for the
  four required plugins. Missing executables are failures.
- Fonts: `overglot_overlay::layout::font_families()` plus the configured family.
  The doctor checks for known CJK/Cyrillic-capable families and reports a
  warning when none is found; it does not claim glyph coverage.
- OCR/lexicon: `ModelManager::status/verify` and `LexiconInstaller::verify`.
- Config/setup: `SettingsController::load` warnings and `SetupFacts`.
- Provider: `Config::primary_engine_ready()` only; no network request.
- Outputs: `query_outputs()`, configured connector presence, and scale factor.
- Layer-shell: add a read-only registry probe in `overglot-overlay` that binds
  `zwlr_layer_shell_v1` and `wl_compositor` without creating a surface. This is
  a small addition rather than a second protocol implementation in the app.
- KWin exclusion: `KwinCaptureExclusion::probe()`.

Alternative: start the real capture/overlay stack and inspect it. Rejected
because it opens a portal dialog and is not read-only.

### 5. Severity policy

- Failure: unsupported session, missing portal, missing GStreamer command or
  plugin, missing/corrupt required OCR models, missing configured monitor,
  in-place/overlapping placement without KWin exclusion.
- Warning: missing English lexicon (filter fails open), missing recommended
  fonts, fractional scale, ambiguous output without a configured monitor,
  incomplete setup confirmations, translation credential missing for a disabled
  provider, unvalidated grant.
- Ok: all checks that could be verified locally pass.

This keeps the command useful without blocking on optional assets or conditions
that the runtime already handles gracefully.

### 6. Output and redaction

Print one line per check:

```text
[ok]      session      KDE Plasma Wayland
[failure] gstreamer    missing plugin fdsink
          fix          install the GStreamer base plugins
```

The final line summarizes failures and warnings. Messages pass through the
existing `RedactionRegistry` before printing; keys and tokens are only reported
as configured or missing. Check identifiers are stable and documented for bug
reports.

### 7. Exit codes

`0` when no required check fails, `1` when at least one check fails, `2` for an
unsupported argument. Warnings never fail the command. This lets scripts and
bug-report templates distinguish "usable with caveats" from "cannot run".

## Risks / Trade-offs

- **False negatives from environment probes** -> Mark uncertain checks as
  warnings, name the limitation in the output, and keep the runtime as the final
  authority.
- **False confidence from a portal name check** -> Report reachability, not a
  functional ScreenCast test; the first real capture remains the validation.
- **Duplicated capability logic** -> Reuse `backends`, `query_outputs`,
  `ModelManager`, and `KwinCaptureExclusion`; only add the layer-shell probe
  because no read-only API exists.
- **Hung D-Bus or Wayland call** -> Per-check timeout plus process exit.
- **Secrets leaking through error strings** -> Run every message through the
  redaction registry and never include raw config values.
- **Font coverage is heuristic** -> Only warn, and never claim a font covers all
  glyphs.

## Migration Plan

Additive CLI and documentation only. No config migration or release-asset
change. If the command is removed later, no persisted state needs cleanup.

## Open Questions

- Whether to add a machine-readable mode after the text command has been used in
  real bug reports. It is deliberately deferred because the proposal scopes the
  first version to human-readable output.
