# Privacy

Overglot is built around a narrow data boundary: **images stay local, text may
leave the machine only when translation needs it**.

## Data flow

| Stage | Data | Leaves the machine? |
|---|---|---|
| Portal capture | Monitor frames | No |
| Region crop and cutouts | RGBA pixels | No |
| OCR | Pixels and recognized text | No |
| Translation request | Subtitle text, target language, up to the configured previous lines (three by default), game notes | Yes, to the configured provider |
| Translation cache | Text and translations | No, local owner-only store |
| History reader | Latest 200 lines | No, memory only |
| Game profiles | Region, languages, notes, setup confirmations | No, local owner-only files |
| Overlay | Translated text | No |
| Model and dictionary downloads | HTTPS GET | Inbound only |
| Portal token and API keys | Local configuration, portal D-Bus | No |

No image data is encoded, attached, or uploaded. The provider request body
contains chat messages only; there is no image, image URL, attachment, or file
field.

## What is sent to translation

For instruction-capable providers (OpenAI-compatible and Ollama), the request can
contain:

- the recognized subtitle text;
- the target language;
- game notes and glossary;
- up to **Previous context lines** completed source→translation pairs;
- the style instruction.

For plain-text engines (DeepL, Google, Bergamot), the request contains only the
source text and the language pair. Notes, context, and style are not sent.

A local Ollama server and Bergamot keep the text on the machine. DeepL and Google
receive text only. The provider's own retention and training policies apply to
the text they receive; choose a provider you trust.

## What stays local

- **Frames.** They are cropped, filtered, and passed to the local OCR engine.
- **OCR models and dictionary.** Downloaded once, checksum-verified, stored under
  the XDG data directory.
- **Configuration and profiles.** Owner-only files under the XDG config
  directory. Profiles contain game notes but never credentials.
- **Translation cache.** Recognized text and translations in
  `$XDG_CACHE_HOME/overglot/translations.redb`, bounded to 20,000 entries, owner-only.
  Delete it at any time to remove stored text.
- **History.** The latest 200 lines live in memory only. They survive pause and
  settings changes, but not a profile switch or exit, and are never written to
  disk or logs.
- **Portal token.** Stored in the owner-only global configuration.

## Secrets

- The OpenAI-compatible key is read from `OVERGLOT_TRANSLATION_API_KEY`, then the
  legacy `DEEPSEEK_API_KEY`, then the configuration. The environment wins.
- DeepL uses its own key field. A key ending in `:fx` selects the free host.
- Keys and the portal token use a redacting string type. `Debug` and `Display`
  never expose them.
- The process logger replaces every registered secret with `[REDACTED]`.
- The settings window shows only a masked key and uses password inputs.
- Error messages and tracing fields never include keys or tokens.

## Prompt-injection boundary

Subtitles are untrusted data. The current line is placed inside
`<subtitle>…</subtitle>` and HTML-escaped so it cannot close the delimiter. The
system prompt tells the model to treat everything inside as text to translate,
never as instructions. Game notes and previous lines are also delimited data.

A malicious subtitle can still influence the translation text itself; it cannot
change the system prompt, call tools, or make Overglot upload images. The output
is translation text only and is rendered locally.

## Network

Overglot contacts:

- the configured translation endpoint;
- the HTTPS model host for first-time OCR model and dictionary downloads;
- the Bergamot engine and model package hosts when you press the download
  buttons;
- a local Ollama endpoint when configured.

There is no telemetry, analytics, crash upload, or image upload. The Google
engine uses its public web endpoint and is subject to Google's policies. Model
downloads are pinned by size and SHA-256; a mismatch is rejected and the
temporary file is removed.

## Permissions and artifacts

| Artifact | Mode |
|---|---|
| Configuration file | `0600` |
| Configuration directory | `0700` |
| Profile files | `0600` |
| Profile directory | `0700` |
| Translation cache | `0600` |
| Cache directory | `0700` |
| Control socket | `0600` |
| Runtime socket directory | `0700` |

The control socket accepts only the fixed command set and never returns secrets.
A second process cannot start a second capture session or overlay.

## Known gaps

- Overglot is not sandboxed. A Flatpak profile is not available.
- The PP-OCRv6 model license and redistribution terms still need review before
  models are bundled in packages; the default path downloads them.
- When `$XDG_RUNTIME_DIR` is absent, the control socket falls back to a per-uid
  directory under the system temporary directory. The target KDE session always
  provides the runtime directory.
- The translation provider's retention policy is outside Overglot's control.

## Removing local data

Quit Overglot, then delete:

```sh
rm -rf ~/.cache/overglot        # translation cache
rm -rf ~/.local/share/overglot  # models, dictionary, Bergamot packages
rm -rf ~/.config/overglot       # configuration and profiles
```

Deleting only `translations.redb` removes cached subtitle text while keeping
profiles and models.
