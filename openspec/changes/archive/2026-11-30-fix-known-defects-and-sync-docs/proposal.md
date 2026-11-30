# Proposal

## Why

The last runtime fix (`3eabb01`) resolved four critical pipeline defects, but its
archived audit explicitly deferred six correctness defects. Published docs also
still describe behavior that the same release removed. This change closes those
gaps so runtime behavior matches the specs and users are not misled by stale
documentation.

## What Changes

- **KWin exclusion freshness:** require capture-exclusion confirmation newer
  than the mark recorded before the overlay surface is created. A report from a
  previous surface SHALL NOT release the first draw.
- **Bergamot sidecar timeout:** bound every sidecar frame read. On a stalled or
  wedged sidecar, terminate and restart it, fail the current request, and keep
  later requests usable.
- **OCR integrity on load:** verify model size and SHA-256 before loading, not
  only file presence and size. A same-size corrupt or tampered model SHALL keep
  OCR unavailable and expose a repair state.
- **Premature stream end:** require the provider's explicit stream-completion
  signal. EOF after partial content without completion SHALL be a failed
  translation, not a truncated final result, and SHALL NOT enter the cache.
- **Hygiene false positives:** stop removing trailing lines solely because they
  begin with phrases such as `note:`, `explanation:`, `this means`, `here is`,
  or `i hope`. Legitimate dialogue SHALL survive; only unambiguous provider
  wrappers or explanations SHALL be stripped.
- **Launch reply handling:** propagate `Resume` and `Capture` replies in
  `overglot launch`. When capture cannot be confirmed, report the failure and
  do not execute the game command. Application startup failure keeps its
  existing warn-and-execute behavior.
- **Documentation synchronization:** remove the retired cross-line duplicate
  suppression and `duplicate_outputs_suppressed` diagnostic, use the configured
  streaming timeout instead of a fixed two-second bound, call the persistent
  cache a redb cache instead of a journal, drop references to archived change
  tasks, and describe the project as code-complete with live validation pending
  rather than feature-complete.
- Add regression tests for each correctness fix.

Out of scope: LAN OCR offload, fractional scaling, multi-monitor capture
selection, new translation engines, packaging, model-license work, and the live
KDE/provider validation matrix. The local-only privacy guarantee stays
unconditional.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-integration`: KWin capture-exclusion evidence must be newer than the
  surface-creation mark; stale reports cannot satisfy the overlay gate.
- `translation`: bounded sidecar reads with restart/recovery, explicit stream
  completion, and narrower output-hygiene stripping.
- `subtitle-ocr`: model integrity is verified on every load, not just at
  installation or download.
- `game-profiles`: launch-time activation must confirm capture before executing
  the game command and must surface control-reply failures.

## Impact

- **Code:** `overglot-app` KWin gate and launch command, `overglot-bergamot`
  sidecar protocol/client, `overglot-ocr` model manager/load path,
  `overglot-translation` SSE client and hygiene, plus their tests.
- **Behavior:** no new configuration keys, providers, or dependencies. Failure
  cases become explicit instead of being silently accepted.
- **Documentation:** `README.md`, `docs/usage.md`, `docs/pipeline.md`,
  `docs/translation.md`, `docs/performance.md`, `docs/security.md`,
  `docs/ocr.md`, and the spike notes with stale task references.
- **Privacy:** unchanged; recognition and translation boundaries stay as
  documented today.
