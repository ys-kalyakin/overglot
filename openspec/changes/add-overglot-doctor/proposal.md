# Proposal

## Why

Overglot's failures are mostly environment-specific: KDE/Wayland session
capabilities, the ScreenCast portal, GStreamer plugins, fonts, OCR model state,
output geometry, and KWin capture exclusion. Today users and maintainers must
check these by hand with separate commands, which makes first-run setup and bug
reports slow. The release now needs one read-only answer to "is this machine
configured correctly?" without opening a portal dialog or changing state.

## What Changes

- Add an `overglot doctor` CLI command that runs bounded, read-only checks and
  prints one actionable result per check: `ok`, `warning`, or `failure`.
- Cover the current failure surfaces:
  - Wayland/KDE session and compositor identity;
  - XDG Desktop Portal and the KDE ScreenCast backend;
  - `gst-launch-1.0`, `pipewiresrc`, `videorate`, `videoconvert`, and `fdsink`;
  - required CJK and Cyrillic font availability;
  - OCR model verification and English lexicon state;
  - configuration parse warnings and setup confirmations;
  - stored capture grant presence, without claiming to validate it without a session;
  - output enumeration, configured monitor presence, and scale factor;
  - layer-shell and KWin capture-exclusion availability;
  - selected capture and overlay backend readiness;
  - primary translation provider readiness, without a network request.
- Make the command side-effect free: never open a portal dialog, start capture,
  download models, write configuration, or include secrets in output.
- Use explicit exit codes: `0` when required checks pass (warnings allowed),
  `1` when a required check fails, and `2` for invalid command arguments.
- Document the command in both language editions and in `--help`. A
  machine-readable/JSON mode and automatic fixes are out of scope for this
  change.

## Capabilities

### New Capabilities

- `environment-diagnostics`: read-only diagnostics for the user's runtime
  environment, setup, and backend prerequisites, with actionable results,
  redaction, no side effects, and stable exit behavior.

### Modified Capabilities

None.

## Impact

- New diagnostics module in `crates/overglot-app`, plus the CLI dispatch and
  help text in `crates/overglot-app/src/main.rs`.
- Reuses existing probes and state from `overglot-capture`, `overglot-overlay`,
  `overglot-ocr`, and `overglot-settings`; `zbus` is already a dependency.
- Adds unit tests for check aggregation, exit codes, and secret redaction; live
  portal and compositor checks remain manual or ignored tests.
- Updates `docs/book/en/src/troubleshooting.md` and the Russian edition, and the
  command list in `docs/book/en/src/usage.md` and its Russian counterpart.
- Does not change the configuration schema, runtime behavior, release assets, or
  the settings UI.
