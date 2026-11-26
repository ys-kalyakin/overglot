# Tasks

## 1. Spikes and Fixtures

- [x] 1.1 Record the target environment in `docs/spikes/environment.md`: Plasma/KWin version, Wayland session, portal ScreenCast availability, layer-shell support, GStreamer/PipeWire packages; verify the document lists every capability and version observed.
- [x] 1.2 Build a minimal layer-shell overlay spike and test it above a fullscreen window with clicks passing through; verify on KDE and record a go/no-go with evidence in `docs/spikes/layer-shell.md`; if no-go, stop and revise the design before continuing.
- [x] 1.3 Build a minimal portal capture spike: request a monitor, consume PipeWire frames through GStreamer, crop a region, and save sample frames; verify captured frames are correct and record stream size, scale behaviour, and restore-token behaviour in `docs/spikes/portal-capture.md`.
- [x] 1.4 Benchmark PP-OCRv6 with `pure-onnx-ocr` on the fixture set; verify the report in `docs/spikes/ocr.md` includes Japanese and English accuracy, p50/p95 latency, empty-frame behaviour, and a go/no-go for `tract` versus the ONNX Runtime fallback.
- [x] 1.5 Benchmark DeepSeek `deepseek-flash` with thinking disabled on fixture subtitles with and without context; verify `docs/spikes/deepseek.md` records p50/p95 latency, token usage, and translation quality samples.
- [x] 1.6 Collect the OCR fixture set: at least two Japanese, two English, and one blank real game frame, each with expected text and source notes; verify the fixtures live under `tests/fixtures/ocr/` and a test loads them all.

## 2. Workspace Foundation

- [x] 2.1 Create the Cargo workspace and crate skeleton for app, core, capture, OCR, translation, overlay, and settings; verify `cargo check --workspace` succeeds and the crate boundaries match the design.
- [x] 2.2 Define core domain types and backend traits: region, frame, OCR outcome, translation context, capture backend, overlay backend, OCR engine, translator, and status events; verify unit tests cover construction invariants and trait object usability.
- [x] 2.3 Implement the TOML configuration schema with defaults, range validation, version field, atomic writes, and owner-only permissions; verify tests cover malformed files, invalid values, defaults, and permission creation.
- [x] 2.4 Add structured logging and diagnostics with central secret redaction; verify a test asserts an API key never appears in log or diagnostic output.
- [x] 2.5 Write the README with build prerequisites, runtime dependencies, and the commands to build and run; verify every documented command works in a clean shell.

## 3. Desktop Integration and Capture

- [x] 3.1 Implement session capability probing and the backend registry with independent capture and overlay overrides; verify tests cover a supported KDE profile, a missing overlay capability, an unavailable forced backend, and independent backend selection.
- [x] 3.2 Implement the portal capture backend: create a screencast session, request monitor sources, persist and reuse the restore token, start the stream, and consume frames through GStreamer; verify on KDE that frames arrive, a 10-second sample can be written to disk, and a second launch with the stored token shows no system dialog.
- [x] 3.3 Implement normalized region cropping and a latest-frame-only delivery channel; verify unit tests show old frames are dropped and memory stays bounded under synthetic load.
- [x] 3.4 Implement coordinate mapping from stream buffer to output logical geometry, region persistence, and calibration errors; verify unit tests cover 100/150/200% scale and an unmatched output, and manually confirm alignment on KDE.
- [x] 3.5 Implement capture session lifecycle handling for EOS, portal closure, monitor disconnect, and reconnect; verify tests with a fake backend and a manual monitor-unplug/replug check.
- [ ] 3.6 Document capture permissions, backend selection, scaling caveats, and reconnect behaviour in `docs/capture.md`; verify an idle 4 fps session meets the measured CPU budget recorded in the document.

## 4. Subtitle OCR

- [x] 4.1 Implement the model manifest, verified download or bundled lookup, checksum validation, atomic installation, and offline errors; verify tests cover success, checksum mismatch, interrupted download, and missing models offline.
- [x] 4.2 Implement the OCR engine adapter using the runtime selected in the spike, including startup warmup for the region size and a configurable inference-thread cap; verify fixture recognition returns the expected text with confidence.
- [x] 4.3 Implement preprocessing, confidence and fragment filtering, reading-order assembly, NFKC and whitespace normalization, and script-based language inference; verify unit tests cover two-line subtitles, full-width characters, low-confidence noise, and mixed scripts.
- [x] 4.4 Implement the explicit no-text outcome and wire it to the blank fixture; verify the blank frame produces no text and no translation request.
- [x] 4.5 Benchmark recognition p50/p95 and CPU on the fixtures, tune the thread count and optional upscale, and record the results in `docs/ocr.md`; verify the report and that the chosen defaults meet the measured budget.
- [x] 4.6 Add the model-management API used by settings to inspect, download, repair, and remove models; verify each operation with tests and document the commands or UI entry points in `docs/ocr.md`.

## 5. Translation

- [x] 5.1 Implement the DeepSeek client with environment-first credentials, non-thinking mode, connection warmup, timeout, and bounded retry/backoff; verify mock-server tests for success, timeout, 429, 5xx, and malformed JSON.
- [x] 5.2 Implement the prompt builder with target language, up to three previous lines, the 20-character minimum context rule, game notes, and subtitle delimiters; verify tests assert the request contents and the untrusted-text boundary.
- [x] 5.3 Implement the translation cache keyed by normalized text plus provider, model, languages, prompt, and game notes, including invalidation and late-result guards; verify tests cover hits, misses, context changes, and late responses.
- [x] 5.4 Implement supersession and output hygiene: one in-flight request, abort on a new line, discard stale results, and strip wrappers or explanations; verify tests cover rapid line changes and noisy provider output.
- [x] 5.5 Implement credential resolution and redaction across config, environment, logs, and diagnostics; verify tests assert precedence, missing-key errors, and that no key value is exposed.
- [x] 5.6 Document provider setup, prompt/context behaviour, cache semantics, failure modes, and retry policy in `docs/translation.md`; verify the documented setup against a real DeepSeek key produces a translation.

## 6. Overlay

- [x] 6.1 Implement the layer-shell overlay backend: create a surface on the selected output, use the overlay layer, set an empty input region, disable keyboard interactivity, and destroy cleanly; verify on KDE that it appears above a fullscreen window and clicks pass through.
- [x] 6.2 Implement text layout and rendering for Cyrillic and Latin text with wrapping, maximum lines, padding, font size, colors, background opacity, and corner radius; verify layout tests for long text and a manual visual check on KDE.
- [x] 6.3 Implement placement and non-overlap validation against the OCR region, including above/below fallback and an error when no valid position exists; verify unit tests cover fitting, intersecting, edge, and impossible placements.
- [x] 6.4 Implement overlay lifecycle: hide on pause, capture loss, error, and quit; verify tests for each command and a manual check that no orphan surface remains after quitting.
- [ ] 6.5 Verify multi-monitor and fractional-scale placement manually and document overlay configuration, placement rules, and known fractional-scale sharpness limits in `docs/overlay.md`.

## 7. Automatic Pipeline

- [x] 7.1 Implement the pipeline state machine with injected capture, OCR, translator, and overlay fakes; verify tests cover idle, watching, settling, translating, showing, paused, and error transitions.
- [x] 7.2 Implement changed-frame gating against the last OCR frame with tolerance and reset on region changes; verify tests for static frames, glyph changes, sub-threshold noise, and region moves.
- [x] 7.3 Implement settle timing and typewriter growth handling, including sentence-end detection and the extra wait; verify fixture tests show one translation for a growing line and correct timing for instant lines.
- [x] 7.4 Integrate duplicate suppression and the translation cache into the loop; verify tests show identical text and OCR jitter reuse cached results while genuine changes trigger requests.
- [x] 7.5 Implement stale-translation policy: hide old translations on new text, linger after no text, and honor zero linger; verify timing tests for each policy.
- [x] 7.6 Implement pause/resume, in-flight cancellation, error recovery, and diagnostics with stage timings and skip reasons; verify tests for pause during translation, OCR failure recovery, translation failure recovery, and diagnostic output; document the state machine and timing in `docs/pipeline.md`.

## 8. Settings and Tray

- [x] 8.1 Implement the settings window shell and live config binding; verify changes persist across restart and invalid values show an error instead of breaking startup.
- [x] 8.2 Implement the region picker with captured-frame preview, drag and adjust, minimum size, confirm, and cancel, using the live capture session without opening a portal dialog; verify manual tests for save, cancel, and missing-capture states.
- [x] 8.3 Implement language, context-size, and game-information settings; verify a language or game-note change clears the translation cache and affects the next request.
- [x] 8.4 Implement credential entry and display, including masking and environment-key precedence; verify tests and a visual check that the key is never shown in full.
- [ ] 8.5 Implement OCR model management UI for status, download progress, repair, and removal; verify tests for each state transition and a manual download/remove cycle.
- [ ] 8.6 Implement the tray entry with status, pause/resume, settings, and quit; verify on KDE that each action works and the status matches the pipeline state.
- [x] 8.7 Implement the first-run checklist and single-instance control socket; verify a second launch opens settings in the running instance and exits, and that incomplete setup leaves the pipeline idle; document the settings and tray in `docs/settings.md`.

## 9. Integration, Packaging, and Validation

- [x] 9.1 Run the full end-to-end flow on KDE with real capture, local OCR, and DeepSeek; verify a Japanese subtitle is translated and displayed with an acceptable latency recorded in the test notes.
- [ ] 9.2 Verify the overlay is never captured: with the overlay visible, confirm the OCR region contains only game content, clicks pass through, and fullscreen visibility holds.
- [ ] 9.3 Add packaging assets: desktop entry, icon, install layout, and runtime dependency documentation; verify a clean install launches and finds models and configuration.
- [ ] 9.4 Perform a performance pass on idle and active sessions, tune sampling, OCR threads, and settle defaults, and record CPU and latency results in `docs/performance.md`.
- [x] 9.5 Perform a privacy and security review: confirm no image upload, no secrets in logs or diagnostics, owner-only config permissions, and untrusted subtitle handling; verify with tests and a written checklist.
- [x] 9.6 Run the complete test suite, `cargo clippy --workspace -- -D warnings`, and `openspec validate add-kde-subtitle-overlay --strict`; verify all pass and write the user guide and troubleshooting section in `docs/usage.md`.

## Workflow follow-up

- Run the project's review process on the implemented change.
- Archive the change with OpenSpec after implementation and verification are complete.
