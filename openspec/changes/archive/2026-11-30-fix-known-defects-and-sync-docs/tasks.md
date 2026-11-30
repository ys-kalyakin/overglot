# Tasks

## 1. KWin exclusion freshness

- [x] 1.1 Add a `kwin.rs` regression test that feeds an excluded report from a previous surface, records a new mark, and asserts the old report does not satisfy `try_exclusion_since`; verify `cargo test -p overglot-app kwin` fails before the fix
- [x] 1.2 Change `try_exclusion_since` to discard reports at or below the mark and return only a newer excluded report; verify the new test and the existing `wait_for_exclusion_since` tests pass

## 2. Bergamot sidecar timeout

- [x] 2.1 Extend the fake sidecar or its test harness to write a partial frame and then stop; verify a test reproduces the hang with a short read deadline
- [x] 2.2 Implement a deadline-aware frame read that abandons the request and terminates the sidecar on timeout or partial-frame silence; verify the sidecar and translator tests pass
- [x] 2.3 Add a test that a request made after a timed-out sidecar starts a fresh process and succeeds; verify `cargo test -p overglot-bergamot` passes

## 3. OCR verification on load

- [x] 3.1 Add a model-manager test that changes a model file without changing its byte size and asserts verification fails with a checksum error; verify the test fails against the size-only path
- [x] 3.2 Call `ModelManager::verify()` before constructing the OCR engine in `runtime/services.rs` and map failures to the existing OCR error path; verify the new test and `cargo test -p overglot-ocr` pass
- [x] 3.3 Verify the runtime load path leaves OCR unavailable with an actionable error when verification fails; add or extend the runtime test for this state

## 4. Stream completion integrity

- [x] 4.1 Add client tests for a stream that sends deltas and then closes without `[DONE]` or `finish_reason`, and for a stream that sends `finish_reason`; verify the first fails and the second succeeds
- [x] 4.2 Track explicit completion in `chat_stream`, treat clean EOF without a completion signal as a provider error, and do not promote leftover partial content; verify `cargo test -p overglot-translation` passes
- [x] 4.3 Verify a truncated stream result is not cached or marked ready by the translation service; add or extend the service test

## 5. Hygiene false positives

- [x] 5.1 Add `clean_output` tests for a legitimate `Note:` subtitle line, a multi-line dialogue whose last line starts with a note-like phrase, and a blank-line-separated explanation; verify the dialogue cases fail before the fix
- [x] 5.2 Remove the phrase-based trailing-line loop and keep only wrapper, fence, quote, label, and blank-line-separated explanation handling; verify the hygiene tests pass

## 6. Launch reply handling

- [x] 6.1 Add a test around launch reply handling that aborts on a capture error or timeout and proceeds only on `Started`, `StartedWithToken`, or `AlreadyActive`; verify `cargo test -p overglot-app launch` covers both paths
- [x] 6.2 Make control-socket `Resume` wait for the runtime to apply it, then send `Resume` and `Capture` through the control client with their timeouts, inspect both replies, and return an actionable error before `exec_command` on failure; verify the new test and existing launch argument tests pass

## 7. Documentation synchronization

- [x] 7.1 Update `README.md`: remove the cross-line duplicate-suppression claim and `duplicate_outputs_suppressed`, describe the redb cache instead of a journal, and change "feature-complete for the MVP" to code-complete with live validation pending; verify the README no longer contains the retired terms
- [x] 7.2 Update `docs/usage.md`: remove cross-line duplicate suppression, correct the cache description, and document that `overglot launch` aborts when capture cannot be confirmed; verify the described commands and behavior match the specs
- [x] 7.3 Update `docs/pipeline.md`: remove cross-line duplicate suppression and the retired diagnostic while keeping adjacent OCR-variant and within-response deduplication; verify no `duplicate_outputs_suppressed` references remain
- [x] 7.4 Update `docs/translation.md`: use the configured streaming timeout, call the persistent store a redb cache, and document sidecar timeout/restart, explicit stream completion, and narrowed hygiene behavior; verify the descriptions match the modified translation spec
- [x] 7.5 Update `docs/performance.md`: replace the fixed two-second streaming bounds with the configured timeout and remove the stale task 7.3 reference; verify no `min(2 s` or archived-task references remain
- [x] 7.6 Update `docs/security.md`: replace journal wording with the redb cache and keep the local-only privacy guarantee unconditional; verify the privacy boundary still says images never leave the machine
- [x] 7.7 Remove stale archived-task references from `docs/ocr.md`, `docs/spikes/ocr.md`, and `docs/spikes/layer-shell.md`; verify `rg -n "task (7\\.3|8\\.5|7\\.2|4\\.5|6\\.5)" docs README.md` returns no matches
- [x] 7.8 Run `rg -n "duplicate_outputs_suppressed|append-only journal|min\\(2 s" README.md docs` and verify no stale matches remain

## 8. Integration verification

- [x] 8.1 Run `cargo fmt --check`, `cargo check --workspace --locked`, and `cargo test --workspace --locked`; verify all pass
- [x] 8.2 Run `openspec validate fix-known-defects-and-sync-docs --json` and `openspec validate --all --json`; verify both report no errors
- [x] 8.3 Review the final diff for privacy-language changes and confirm the deleted LAN OCR proposal is not reintroduced; verify `openspec list --json` shows only this change
