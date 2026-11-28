# Design

## Context

The dependency graph is a star: every crate depends only on `overglot-core`; only
`overglot-app` depends on the rest. That makes `overglot-core` the only cycle-free
home for anything shared by `overglot-settings` and `overglot-translation`.

Current shape of the hotspots (see proposal.md — Why):

- `runtime.rs` (2 499 lines): `Runtime` struct at 145, one impl block 193–1667
  containing `handle_command` (314), capture lifecycle (`start_capture` 616,
  `stop_capture_session` 814, `start_picker` 999, `poll_capture` 1064),
  service wiring (`poll_services` 1130–1232, `tick` 1233, `apply_actions` 1242,
  `show_overlay` 1279), and settings/tray glue (`open_settings` 1605). Free
  helpers (`RuntimeCommand`, `capture_plan`, `token_target_mismatch`, …) live
  above the struct; a unit-test module starts at 1678.
- `pipeline/state.rs` (1 562 lines): the `Pipeline` state machine (impl 256–1396)
  plus pure text heuristics as free functions (1402–1562: `line_visible_since`,
  `is_growth`, `collapse_adjacent_duplicate_entries`, `is_truncation`,
  `collapse_whitespace`, `is_jitter`, `edit_distance`, `ends_sentence`,
  `text_similarity`) with unit tests.
- Credential policy in three places: `overglot-settings/src/credentials.rs`
  (constants + `ResolvedCredential` resolver), `overglot-translation/src/credentials.rs`
  (its own copies of the same constants + resolver returning `TranslationError`),
  and `overglot-app/src/settings_ui/pages.rs:298` and `:1343` re-scanning the env
  names inline for UI summaries.
- The uncommitted working tree is all one feature: `.github/workflows/release.yml`,
  `NOTICE.md`, `scripts/fetch-lexicon.sh`, `crates/overglot-ocr/{build.rs,build/,data/,src/lexicon.rs}`
  belong to the completed `filter-ocr-gibberish` change (release.yml references the
  lexicon fetch).

## Goals / Non-Goals

**Goals:**

- Mechanically verifiable code motion: every split leaves the public behavior and
  the integration test suite (`overglot-app/tests/pipeline.rs`) untouched.
- One authoritative implementation of the env-over-config credential policy.
- A working tree whose history reads as one feature per commit again.

**Non-Goals:**

- No redesign of the 50 Hz busy-poll loop into an event-driven waker model (the
  `wip:` overlay work just landed there; it should settle first).
- No split of `overglot-overlay` (`picker.rs` 1 718, `backend.rs` 1 474) — stable
  and benchmark-covered, and not part of the observed debt hotspots.
- No behavior, config-format, or spec changes.

## Decisions

### D1: Split `runtime.rs` into a directory module by pure code motion

New layout under `crates/overglot-app/src/runtime/`:

- `mod.rs` — `Runtime` struct, `run` loop, `handle_command`, `setup_facts`,
  `open_settings`, tray glue, the internal test module (split across the new
  files' test modules as they move).
- `commands.rs` — `RuntimeCommand`, control-socket path helper, entry glue.
- `capture.rs` — `CapturePlan`, `capture_plan`, `build_capture_request`,
  `capture_target_changed`, `token_target_mismatch`, `StartedCapture`,
  `start_capture`, `stop_capture_session`, `start_picker`, `poll_capture`.
- `services.rs` — `poll_services`, `tick`, `apply_actions`, `show_overlay`, and
  the OCR/translation/overlay event handling.

Rationale: `Runtime`'s fields are heavily interdependent (`pipeline_active`,
generations, overlay state are touched from every handler), so a trait- or
actor-based decomposition would invent artificial boundaries. Directory modules
with `impl Runtime` blocks spread over files give file-level focus now and cheap
extraction targets later, when the event-loop redesign happens. Rejected: leaving
the file as is (it is the fastest-growing file, +833 lines in the last commit);
trait-based split now (premature, and the poll-loop redesign is explicitly out of
scope).

### D2: Extract pipeline heuristics into `pipeline/heuristics.rs`

Move the free functions at `state.rs:1402–1562` plus their unit tests into
`crates/overglot-app/src/pipeline/heuristics.rs`. `Line` / `LineState` /
`PendingRequest` stay in `state.rs` with the `Pipeline` machine. Rationale: the
heuristics block is already pure functions with no struct state — the extraction
is mechanical and makes the text-similarity rules independently testable. Rejected:
also moving `Diagnostics` or the event enums (they are part of the machine's
public surface; moving them is churn without focus).

### D3: Shared credential resolver in `overglot-core`

New `overglot-core::credentials`:

- `pub const TRANSLATION_API_KEY_ENV`, `pub const DEEPSEEK_API_KEY_ENV`
  (single definition of both names).
- An origin-aware resolver, e.g. `resolve_key(env: impl Fn(&str) -> Option<String>,
  config: Option<&SecretString>) -> Option<(SecretString, CredentialOrigin)>`
  with `CredentialOrigin::{Environment, Config}`, encoding "environment wins,
  blank values ignored, legacy `DEEPSEEK_API_KEY` remains a fallback" once.

Thin wrappers keep each crate's public surface unchanged:

- `overglot-settings` keeps `ResolvedCredential` / `CredentialSource::label()`
  (UI concerns) built on the core resolver; `controller.rs` and `credentials.rs`
  drop their duplicated constants.
- `overglot-translation` keeps its `TranslationError::MissingCredential` mapping.
- `settings_ui/pages.rs` drops both inline env scans and calls the resolver.

Rationale: the star graph makes core the natural shared kernel (it already owns
`SecretString`); putting the resolver in `overglot-settings` instead would make
`overglot-translation` depend on the app-config crate, inverting the layering.
Reinjected-alternative rejected: copy-keeping the constants with a compile-time
cross-reference test — still two sources of truth.

### D4: Document `OVERGLOT_NO_SETTINGS`, do not remove it

The switch (`runtime.rs:278`) skips auto-opening settings when setup is
incomplete — useful for headless/CI smoke runs and dev iteration. Assumption:
keep it and document it in `docs/usage.md`'s troubleshooting/developer area
together with `RUST_LOG=debug`. If more dev switches appear, consolidate them
into a small `dev_switches` module then; a single undocumented one does not
warrant that yet.

### D5: Clear the ground first (Phase 0), refactor after

Task order: commit the completed `filter-ocr-gibberish` work (all untracked files
belong to it) → archive the two fully complete changes
(`filter-ocr-gibberish`, `add-per-game-text-reveal`) → leave
`fix-capture-monitor-switch` open and record manual check 5.4 as pending in its
notes → then start the splits. Rationale: refactoring a 2.5k-line file on top of
an entangled `wip:` base makes review impossible; a clean base makes each split a
reviewable, revertible commit. The `spikes/` code projects stay (excluded from
the workspace, referenced only by `docs/spikes/` reports, zero build cost).

## Risks / Trade-offs

- [Hidden coupling surfaces during the runtime split] → move one module per
  commit, run `cargo test -p overglot-app` and `cargo clippy --workspace` after
  each; visibility changes stay `pub(crate)`-minimal.
- [Credential consolidation changes an error path subtly] → behavior is pinned by
  existing tests (`controller.rs` env-precedence test, `translation` resolver
  tests); wrappers must contain no logic beyond error mapping.
- [Moved unit tests rot away from their subjects] → each moved test module lives
  in the same file as the moved code and keeps its name.
- [Phase 0 mixes release-infra files into a "gibberish filter" commit] → the
  lexicon and release workflow are one feature by design (`release.yml` requires
  `OVERGLOT_REQUIRE_LEXICON=1`); commit them together and say so in the message.

## Migration Plan

Single working-tree sequence, no deploy implications: Phase 0 commits/archives,
then D1–D4 as small commits. No config or data migration. Rollback is `git revert`
per split commit; nothing external depends on the module layout.

## Open Questions

None blocking. D4 documents the switch by assumption — removing it instead is a
one-line reversal at apply time if the user prefers.
