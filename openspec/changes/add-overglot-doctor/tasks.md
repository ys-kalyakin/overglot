# Tasks

## 1. Report model and CLI entry point

- [x] 1.1 Add `crates/overglot-app/src/doctor.rs` with `CheckId`, `CheckStatus`, `Check`, `DoctorReport`, aggregation, and exit-code helpers; verify unit tests cover all-pass, warning-only, and failure reports.
- [x] 1.2 Add the `Probes` abstraction and a `LiveProbes` implementation boundary; verify tests can substitute fake probes without touching the host session.
- [x] 1.3 Dispatch `overglot doctor`, add it to `--help`, and add the module to `lib.rs`; verify `cargo run -p overglot-app -- --help` lists the command and an unknown doctor option exits `2`.

## 2. Environment and capture toolchain checks

- [x] 2.1 Implement the session check from `backends::probe_environment()`; verify a KDE Wayland fixture passes and an X11 fixture fails with remediation.
- [x] 2.2 Implement the portal check with a bounded `zbus` session-bus name-owner probe; verify missing portal and reachable portal fixtures produce the expected status.
- [x] 2.3 Implement the GStreamer check for `gst-launch-1.0` and `gst-inspect-1.0` plus `pipewiresrc`, `videorate`, `videoconvert`, and `fdsink`; verify a command-runner fake covers present, missing executable, and missing plugin cases.

## 3. Setup, assets, and provider checks

- [x] 3.1 Implement the config and setup check using `SettingsController::load` warnings and `SetupFacts`; verify warnings and incomplete confirmations are reported without failing the command.
- [x] 3.2 Implement the OCR model and lexicon checks using `ModelManager` and `LexiconInstaller`; verify missing, partial, corrupt, and ready states map to the documented severities.
- [x] 3.3 Implement the font check using `font_families()` and the configured family; verify installed and missing recommended families produce pass and warning results.
- [x] 3.4 Implement the primary-provider check using `Config::primary_engine_ready()` only; verify a configured key passes, a missing required key fails, and no network request is made.
- [x] 3.5 Implement the capture-grant check as presence-only; verify the output never claims the token is valid without a session.

## 4. Output and backend checks

- [x] 4.1 Implement the output check using `query_outputs()` plus the configured connector and scale; verify configured, missing, ambiguous, and fractional-scale fixtures.
- [x] 4.2 Add a read-only layer-shell registry probe in `overglot-overlay` that binds `zwlr_layer_shell_v1` and `wl_compositor` without a surface; verify the doctor maps success and failure correctly.
- [x] 4.3 Implement the KWin exclusion and overlay-mode check using `KwinCaptureExclusion::probe()` and the active profile; verify Below/Above passes without exclusion and In place/overlapping fails without it.

## 5. Rendering and safety

- [x] 5.1 Render the ordered report with stable check identifiers and remediation lines; verify a golden-style output test covers the format.
- [x] 5.2 Pass every message through `RedactionRegistry`; verify configured keys and tokens never appear in stdout or stderr.
- [x] 5.3 Wrap each check in the bounded-execution helper; verify a deliberately hung fake probe becomes a timeout result and the later checks still run.
- [x] 5.4 Verify exit codes `0`, `1`, and `2` with fake probe sets and confirm warnings alone exit `0`.

## 6. Documentation and integration verification

- [x] 6.1 Add `overglot doctor` to the command list in `docs/book/en/src/usage.md` and `docs/book/ru/src/usage.md`, and make it the first diagnostic step in both troubleshooting pages.
- [x] 6.2 Add the doctor output and exit-code explanation to both language editions; verify `scripts/check-docs-parity.sh` and `scripts/build-docs.sh` pass.
- [x] 6.3 Run `cargo fmt --all --check`, `cargo check --workspace`, and `cargo test --workspace`; verify all pass.
- [x] 6.4 Smoke-test `overglot doctor` on a supported KDE Wayland session and in a forced X11 environment; verify the supported run exits `0`, the unsupported run exits `1`, and neither opens a portal dialog.
