# Proposal

## Why

Many games on Linux/Wayland are Japanese- or English-only, and existing screen translators are Windows-centric, capture the whole screen, and often send raw frames to the cloud. On KDE Plasma Wayland there is no practical real-time subtitle translator that combines local OCR, a click-through overlay, and a configurable subtitle region. This change delivers that MVP so a player can select the subtitle area once and get automatic translations while playing.

## What Changes

- Add a new Rust application, `overglot`, with a capability-based desktop integration layer: capture and overlay are pluggable backends, and KDE Plasma 6 Wayland is the first supported target.
- Capture a monitor through the XDG Desktop Portal ScreenCast API and PipeWire; let the user pick the subtitle rectangle from a captured frame and store it in normalized monitor coordinates so it survives resolution and scale changes.
- Recognize Japanese and English subtitles locally with PP-OCRv6 (detection + recognition, ONNX via `tract`), including confidence filtering, empty-frame detection, line grouping, and text normalization.
- Translate recognized text with DeepSeek `deepseek-flash` in text-only, non-thinking mode, using the previous lines and user-provided game information as context; cache results and cancel obsolete requests.
- Run an automatic pipeline: sample the region at 3–5 fps, skip unchanged frames, wait for text to settle, handle typewriter-style text growth, deduplicate repeats, hide stale translations, and support pause/resume from the tray. No global hotkeys.
- Draw translations in a click-through layer-shell overlay strip placed outside the OCR region, with validation that prevents the overlay from overlapping the captured area.
- Provide settings for the subtitle region, monitor, source/target languages, game context, OCR models, API key, and overlay appearance.
- **Out of scope for this change:** GNOME and wlroots support, X11, in-place translation over the original text, HDR, Gamescope/Steam Deck, multiple translation regions, ignore-phrase and exclude-region filters, per-game profiles, a translation history window, TTS/STT, and local LLM translation. The backend contracts should leave room for these later without committing to them now.

## Capabilities

### New Capabilities

- `desktop-integration`: Detects compositor capabilities, registers capture and overlay backends, selects defaults, supports manual backend overrides, and reports unsupported environments clearly.
- `screen-capture`: Captures a monitor through the portal, exposes a frame stream, models the selected subtitle region, maps stream pixels to output coordinates under fractional scaling, and manages the capture session lifecycle.
- `subtitle-ocr`: Defines the local OCR engine contract, implements PP-OCRv6 for Japanese and English, manages OCR model files, and produces filtered, normalized text with presence and confidence information.
- `translation`: Defines the translation provider contract, implements the DeepSeek provider, builds context-aware prompts, caches translations, and handles cancellation, timeouts, and stale results.
- `subtitle-overlay`: Renders translations in a click-through layer-shell strip, positions it without covering the OCR region, and handles visibility and lifecycle.
- `auto-translation-pipeline`: Orchestrates the automatic loop from frame sampling through OCR, settling, deduplication, translation, and display, including pause/resume and stale-result handling.
- `app-settings`: Defines persisted configuration, the region picker with captured-frame preview, tray controls, and credential and model settings.

### Modified Capabilities

None. This is the project's first capability set.

## Impact

- New Rust application and workspace; expected crates include `tokio`, `ashpd`, GStreamer bindings, `pure-onnx-ocr`/`tract`, `image`, `reqwest`, `serde`/`toml`, `smithay-client-toolkit`, text rendering crates, and a StatusNotifierItem tray crate.
- New runtime dependencies: XDG Desktop Portal with ScreenCast, PipeWire, and GStreamer on KDE; PP-OCRv6 ONNX models (tens of megabytes) downloaded or bundled with checksum verification; DeepSeek API access and key.
- Target environment: KDE Plasma 6.7+ on Wayland first. GNOME, wlroots compositors, X11, HDR, and Gamescope are explicitly unsupported in this change.
- Privacy: captured frames are processed locally; only recognized subtitle text is sent to DeepSeek. API keys must not be logged.
- Technical risks to validate in implementation: layer-shell visibility above fullscreen windows on KWin, portal buffer size and restore-token behavior under fractional scaling, Japanese OCR accuracy and latency on real game subtitles, and DeepSeek translation latency with thinking disabled.
