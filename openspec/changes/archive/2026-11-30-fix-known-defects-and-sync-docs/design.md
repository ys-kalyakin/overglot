# Design

## Context

See `proposal.md` for motivation. The six defects share one property: each is a
silent success path around a failure that the specs already treat as fatal. The
fixes stay inside existing modules and do not add configuration or providers.

## Goals / Non-Goals

**Goals:**

- Make stale KWin reports, stalled Bergamot reads, corrupt OCR files, truncated
  SSE streams, and misleading hygiene matches fail explicitly.
- Make `overglot launch` wait for capture confirmation before starting a game.
- Bring published docs back in line with behavior shipped in `3eabb01`.
- Add one regression test per correctness fix.

**Non-Goals:**

- Rewriting the control protocol, sidecar protocol, OCR engine, or translation
  pipeline.
- Adding retries beyond the existing bounded behavior.
- Changing the local-only privacy guarantee or any live-validation scope.

## Decisions

### KWin: honor the surface mark

`KwinCaptureExclusion` already counts every report. `try_exclusion_since(mark)`
will ignore reports at or below the mark and return only a newer excluded report
for this process. Old reports are drained and discarded, so they cannot release a
recreated surface. `wait_for_exclusion_since` keeps its existing mark check; both
paths use the same rule. A unit test feeds an old report, then a new one, and
asserts that only the new one satisfies the gate.

*Alternative rejected:* resetting the report counter when a surface is created.
The counter is shared across surfaces and resets would race with late reports
from the previous surface.

### Bergamot: bounded frame reads with restart

The sidecar reader will read frames through a deadline-aware loop rather than a
plain blocking `read_exact`. On timeout, the current request returns a provider
error and the sidecar state is taken and dropped, which kills the child. The
next request creates a fresh process. The mutex is released before restart so a
stalled worker cannot wedge later requests.

*Alternative rejected:* relying on the outer per-engine timeout. It abandons the
`spawn_blocking` future but leaves the sidecar thread and child alive, so the
next request still waits on the same mutex.

### OCR: verify before load

The runtime load path will call `ModelManager::verify()` immediately before
constructing `PpOcrV6Engine`. The existing status check stays for UI state and
fast feedback, but it no longer authorizes loading. Verification runs on the
existing OCR loader thread, so startup and settings remain responsive. A failed
verification maps to the existing model error path and leaves OCR unavailable.

*Alternative rejected:* caching a successful digest in memory. It would miss a
file replaced between runs and contradicts the requirement to verify on every
load.

### SSE: explicit completion

`chat_stream` will track whether the provider signalled completion. For
OpenAI-compatible SSE, a `[DONE]` sentinel or a final choice carrying
`finish_reason: "stop"` counts as completion; other terminal finish reasons
(`length`, `content_filter`, `tool_calls`, `insufficient_system_resource`,
`aborted`) are failures. For Ollama, the final NDJSON object carrying
`done: true` is the completion signal. Clean EOF without the relevant signal is
a provider error in both clients. Leftover buffered content is still parsed, but
it cannot promote a partial stream to success. The error path drops the partial
text, so it cannot be cached.

*Alternative rejected:* accepting any non-empty accumulated content at EOF. That
is the current defect and turns network truncation into a plausible translation.

### Hygiene: preserve ambiguous trailing lines

The phrase-based trailing-line loop is removed. Wrapper, fence, label, quote,
and blank-line-separated explanation handling stay. A trailing line that is not
separated from the translation by a blank line or fence is treated as subtitle
text, even when it starts with `note:` or a similar phrase. Tests cover a
single-line `Note:` translation and a multi-line response where the last line is
dialogue.

*Alternative rejected:* keeping the prefixes but requiring punctuation or a
second line. Those rules still delete legitimate dialogue and are harder to
explain than preserving ambiguity.

### Launch: confirm before exec

`launch_command` will send `Resume` and `Capture` with the control client's
timeouts and inspect both replies. The control socket will handle `Resume` as a
synchronous command, like `Profile`, so its reply means the runtime applied it
rather than only queued it. `Profile` already waits for the runtime and returns
an error on rejection. Capture is confirmed by `Started`, `StartedWithToken`, or
`AlreadyActive`; an error or timeout aborts before `exec_command`. The existing
no-instance and application-startup-failure paths keep their warn-and-continue
behavior.

*Alternative rejected:* firing the commands and sleeping briefly. It has no
observable success condition and keeps the reported defect.

## Risks / Trade-offs

- **Stricter stream completion may reject providers that omit `[DONE]`** ->
  Accept `finish_reason` as a second explicit signal and document the behavior.
- **Hashing large OCR models on every load adds startup time** -> Verification
  stays on the loader thread and only runs when OCR is loaded, not per frame.
- **A hung sidecar now costs a process restart** -> Restart happens only after a
  bounded failure; normal requests keep the warm process.
- **Preserving ambiguous note-like lines may occasionally show model chatter** ->
  The prompt still asks for plain translation, and blank-line-separated
  explanations are still removed.
- **Launch now refuses to start a game when capture fails** -> This is the
  intended contract; the error names the capture failure so the user can fix it.

## Migration Plan

No data or configuration migration. Deploy the code and docs together; rollback
is a normal revert. The OCR model directory and redb cache formats are unchanged.
