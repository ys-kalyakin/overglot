# Privacy and security review

## Data flow

| Stage | Data | Leaves the machine? |
|---|---|---|
| Portal capture | Monitor frames | No |
| Region crop | RGBA pixels | No |
| OCR | Cropped pixels, recognized text | No |
| Translation request | Subtitle text, target language, up to 3 previous lines, game notes | Yes, to the configured provider |
| Translation cache | Recognized subtitle text, translations, game notes | No, local owner-only redb store |
| Translation history | Source text and translations of the latest 200 displayed lines | No, memory only; cleared on exit or profile change |
| Game profiles | Region, languages, game notes, setup confirmations | No, local owner-only files |
| Overlay | Translated text | No |
| Model download | HTTPS GET of pinned model files | Inbound only |
| Portal token / API key | Local config, portal D-Bus | No |

No image data is encoded, attached, or uploaded. The provider request body is
plain chat messages; `crates/overglot-translation/tests/deepseek.rs` asserts
that the body has only `messages`/`content` and no image, image URL, attachment,
or file fields.

The translation-history reader keeps the latest 200 lines that entered the
overlay in runtime memory. The records are never written to disk or to logs,
survive pause and settings changes, and are cleared when the game profile
changes or the process exits.

## Secrets

- `OVERGLOT_TRANSLATION_API_KEY` takes precedence over the configured key;
  `DEEPSEEK_API_KEY` remains a legacy fallback.
- The global config file is created mode `0600`; its directory is mode `0700`.
  Profile files are also mode `0600` in a mode `0700` directory and contain
  game notes but never credentials.
- The API key and portal restore token use `SecretString`, which redacts
  `Debug`/`Display`.
- The process-wide logger wraps stderr with `RedactionRegistry`; every
  registered secret is replaced by `[REDACTED]`. The logging test covers a raw
  accidental key, a typed secret, a diagnostic string, and the portal token.
- The settings UI shows only masked credentials and uses password inputs.
- The single-instance control socket is mode `0600` inside a `0700` directory;
  the server replies only to the fixed command set and never includes secrets.
- Error messages and tracing fields never include the key or token; capture
  errors name the stage and output, not the credential.

## Prompt-injection boundary

Subtitles are untrusted data. The prompt places the current line inside
`<subtitle>…</subtitle>` and instructs the model to treat everything inside as
text to translate, never as instructions. Game notes and previous lines are
also delimited data. Tests cover instruction-like subtitle text and the
delimiter boundary in `crates/overglot-translation/tests/prompt.rs`.

## Network

- Only the configured chat endpoint and the HTTPS model host are contacted.
- Model files are pinned by size and SHA-256; a mismatch is rejected and the
  temporary file is removed.
- The model host is Hugging Face (`https://huggingface.co/PaddlePaddle/...`).
- No telemetry, analytics, crash upload, or image upload exists.

## Local artifacts

Production does not write frames or screenshots. The translation cache is the
only persistent copy of recognized subtitle text and translations:
`$XDG_CACHE_HOME/overglot/translations.redb` (fallback
`~/.cache/overglot/translations.redb`), with the directory mode `0700` and the
store file mode `0600`. It is bounded to 20,000 entries and can be
deleted at any time to remove the stored text.

The ignored `portal_live` test writes `/tmp/overglot-live-full.ppm` and
`/tmp/overglot-live-crop.ppm` only when explicitly run for verification. The
spike scripts under `spikes/` are not part of the application.

## Single instance

- The first process binds `$XDG_RUNTIME_DIR/overglot/control.sock` and creates
  the directory with `0700` and the socket with `0600`.
- A second process can only open the settings window, pause/resume, request
  status, select a profile, open the picker or positioning session, toggle the
  history reader, or quit; it cannot inject arbitrary commands.
- A stale socket file is detected by a failed connect and replaced.
- A second instance cannot start a second capture session or overlay.
- In-place overlay blocks contain only translated text; they are rendered
  locally and are excluded from KWin capture like overlapping panels.

## Checklist

| Check | Evidence |
|---|---|
| No image upload | `deepseek.rs` text-only request assertion; translation code accepts text only |
| No secret in logs | `overglot-app/tests/logging.rs`, config debug-redaction test |
| Owner-only config | `overglot-settings/tests/config.rs` mode assertion |
| Owner-only translation cache | `overglot-translation/tests/persistent.rs` mode assertion |
| Cache text stays local | redb store under `$XDG_CACHE_HOME`; no cache network path |
| History stays in memory | bounded `HistoryBuffer`; no disk or log writes |
| Owner-only control socket | `control.rs` permission test |
| Token not logged | logging test, `SecretString` redaction |
| Untrusted subtitle handling | `prompt.rs` delimiter/instruction tests |
| Model integrity | model manager checksum/install tests |
| Clean shutdown | runtime control/socket cleanup; overlay destroy tests |

## Known gaps

- The PP-OCRv6 model license and redistribution terms still need review before
  bundling models in a package; the default path downloads them.
- The app is not sandboxed. A Flatpak profile is deferred.
- When `$XDG_RUNTIME_DIR` is absent, the control socket falls back to a
  per-uid directory under the system temp directory; the target KDE Wayland
  session always provides `$XDG_RUNTIME_DIR`.
