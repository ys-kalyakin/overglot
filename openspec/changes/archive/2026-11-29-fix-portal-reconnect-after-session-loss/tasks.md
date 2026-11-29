# Tasks

## 1. Portal reconnect fix

- [x] 1.1 Create a dedicated `ashpd::zbus::Connection` per portal attempt and build `Screencast` with `Screencast::with_connection` instead of the process-global `Screencast::new`. Verify a second session starts in the same process with the ignored `portal_live` test or a live two-session check.
- [x] 1.2 Bound connection/proxy/session setup with a 10-second timeout and select it against `CaptureCancel` so a superseded or unresponsive attempt exits. Verify the runtime remains responsive and later attempts do not accumulate `overglot-portal` threads.
- [x] 1.3 Extend `crates/overglot-capture/tests/portal_live.rs` with a second sequential session using the first session's restore token. Verify the test compiles with `cargo check -p overglot-capture --tests`.

## 2. Documentation and verification

- [x] 2.1 Document the fresh-connection rule and bounded setup in `docs/capture.md`. Verify the reconnect section names both behaviors.
- [x] 2.2 Run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`, and `openspec validate "fix-portal-reconnect-after-session-loss" --strict`; confirm all pass.
- [x] 2.3 Reproduce the live sequence: start capture, stop the GStreamer child to end the stream, then run `overglot capture`; confirm the runtime starts a new stream in the same process without restarting and without a hanging portal dialog.
