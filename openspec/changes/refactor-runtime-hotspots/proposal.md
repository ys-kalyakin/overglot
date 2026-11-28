# Proposal

## Why

The integration crate has concentrated into god-files that grow with every feature:
`overglot-app/src/runtime.rs` is 2 499 lines — `Runtime` owns capture lifecycle, region
picker, service wiring, tray, settings, and the control socket, and `poll_services`
alone spans ~475 lines — while `pipeline/state.rs` (1 562 lines) mixes the pipeline
state machine with text heuristics. The credential-resolution policy
("environment beats config") is implemented independently in three crates, a drift
risk on a security-relevant path. An undocumented debug switch (`OVERGLOT_NO_SETTINGS`)
ships in production runtime code. Meanwhile, three completed OpenSpec changes are
unarchived, the finished `filter-ocr-gibberish` work sits uncommitted, and the last
commit checkpoints four concerns in one `wip:` commit. Paying this down now is cheap;
after the next pipeline feature lands on the same files it will not be.

## What Changes

- Split `overglot-app/src/runtime.rs` into focused modules (capture lifecycle,
  service wiring/polling, control-socket and entry glue) while `Runtime` keeps only
  the command loop and dispatch. Pure code motion; no behavior change.
- Split `overglot-app/src/pipeline/state.rs` into the pipeline state machine and a
  text-heuristics module (duplicate collapse, jitter, truncation, growth, similarity,
  edit distance), moving the covering unit tests with the code.
- Consolidate credential resolution into one shared module: the
  `OVERGLOT_TRANSLATION_API_KEY` / `DEEPSEEK_API_KEY` name constants and the
  environment-over-config policy currently re-implemented in `overglot-settings`,
  `overglot-translation`, and twice more inline in `settings_ui/pages.rs`.
- Decide the fate of the undocumented `OVERGLOT_NO_SETTINGS` switch
  (`runtime.rs:278`): document it as a developer switch in `docs/usage.md` or remove
  it.
- Clear the ground before refactoring: commit the completed `filter-ocr-gibberish`
  work, archive the completed OpenSpec changes, and record the one remaining manual
  KDE check of `fix-capture-monitor-switch`.

Out of scope: redesigning the 50 Hz busy-poll `Runtime` loop into an event-driven
waker model, splitting `overglot-overlay` picker/backend, and any behavior or spec
change.

## Capabilities

### New Capabilities

None — this is a pure refactor with no externally observable behavior change, so
`skip_specs: true` is set in `.openspec.yaml`.

### Modified Capabilities

None. `app-settings` already owns the credential-handling requirement and the
consolidation preserves its behavior exactly; the runtime and pipeline splits are
internal code motion.

## Impact

- Code: `crates/overglot-app/src/runtime.rs` (plus new sibling modules),
  `crates/overglot-app/src/pipeline/state.rs` (plus a new heuristics module),
  `crates/overglot-core` (shared credential module), `crates/overglot-settings/src/credentials.rs`,
  `crates/overglot-translation/src/credentials.rs`, `crates/overglot-app/src/settings_ui/pages.rs`.
- Tests: unit tests move with the code they cover; the integration suite
  (`overglot-app/tests/pipeline.rs`) must pass unchanged.
- Docs: `docs/usage.md` (developer switch), OpenSpec change archives.
- No dependency, API, packaging, or behavior changes.
