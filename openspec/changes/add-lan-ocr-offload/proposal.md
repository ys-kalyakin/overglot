# Proposal

## Why

OCR is the dominant local CPU cost of the pipeline: PP-OCRv6 takes about 300 CPU-ms per Japanese pass at 2 threads and can occupy more than one core when subtitles change at the configured sampling rate. That work competes with the game on the same machine. A user-owned PC on the local network can run recognition instead, while capture and overlay must remain on the gaming PC because they are tied to the Wayland compositor.

Today the product explicitly promises that OCR never leaves the machine, so there is no supported way to offload it. This change introduces an explicit, opt-in LAN OCR mode while keeping local OCR as the default.

## What Changes

- Add an opt-in remote OCR mode. When it is enabled, the application sends only the cropped subtitle region to a configured LAN peer and continues to run capture, frame gating, the dialogue pipeline, translation, caching, and the overlay on the gaming PC.
- Add a headless OCR server process that loads and warms PP-OCRv6, serves recognition requests from the LAN, and returns recognized text, confidence, language, and timing.
- Require an explicit endpoint and shared secret for remote mode. The protocol SHALL be versioned and authenticated; internet/WAN transport and third-party OCR services are out of scope.
- Keep local OCR as the default. Remote mode is a deliberate user choice, not an automatic optimization.
- On remote failure, report an OCR transport error, retry with a bounded backoff, and expose the connection state. Automatic mid-session fallback to local OCR is out of scope; the user can switch modes explicitly.
- Apply the existing OCR settings (source language, confidence threshold, minimum characters, inference threads) in both modes, and make the active mode visible in settings and diagnostics.
- Extend settings with remote OCR enablement, address, secret, and timeout; add a first-run choice between local models and a LAN server; show server connectivity and protocol/model compatibility.
- When remote mode is active, local OCR models are not required on the gaming PC. Model download, repair, and removal remain available for local mode.
- Add diagnostics for remote mode: connection state, reconnect count, request timeout, network round-trip, server queue wait, and server-side recognition duration.
- Update README, privacy documentation, performance notes, usage/troubleshooting, and packaging with server deployment and firewall guidance.
- **BREAKING** (privacy contract): the published guarantee "captured images never leave the machine" becomes conditional on remote mode being disabled. This is a spec-level change; the default remains local-only.

Out of scope for this change:

- Moving the dialogue pipeline, translation provider, cache, or settings ownership to the server.
- Supporting several gaming clients against one server, load balancing, or fair scheduling.
- OCR over the public internet, cloud OCR, or automatic discovery of servers.
- GPU acceleration of OCR and changes to the capture or overlay backends.

## Capabilities

### New Capabilities

- `remote-ocr`: Opt-in delegation of subtitle recognition to a configured LAN peer, including mode selection, authenticated and versioned communication, timeouts, reconnect behavior, compatibility checks, server status, and the boundary between local and remote recognition.

### Modified Capabilities

- `subtitle-ocr`: Replace the unconditional local-only image-processing requirement with local-by-default recognition and an explicit opt-in LAN offload path; define behavior when the remote peer is unavailable and preserve the rule that translation requests contain no image data.
- `app-settings`: Add remote OCR configuration and setup behavior: choose local or remote recognition, persist and validate the endpoint and secret, show connectivity and compatibility, and adjust local model requirements when remote mode is active.

## Impact

- **New components:** a headless OCR server and a shared protocol module. The server reuses `overglot-ocr`; the client keeps the existing `Pipeline` and overlay.
- **Affected code:** `overglot-app` OCR worker and runtime status, `overglot-settings` configuration/setup/UI, `overglot-core` DTO/serde touchpoints, and documentation under `docs/`.
- **Configuration:** a new `[remote.ocr]` section with enablement, address, secret, and timeout. Secrets remain redacted from logs and diagnostics.
- **Dependencies:** existing `tokio` networking and `serde`; a framing codec and optional compression are design decisions, not new runtime platforms.
- **Operations:** a second machine with OCR models, a stable LAN link, a listening port, and a shared secret. Encrypted transport (for example WireGuard/Tailscale or TLS) and service packaging are design decisions.
- **Unchanged:** capture portal and PipeWire path, frame gating, dialogue scheduling, translation behavior and cache semantics, overlay rendering, and local OCR when remote mode is off.
