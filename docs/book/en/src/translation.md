# Translation

Overglot turns recognized subtitle text into the target language through a
provider. Several engines are supported, and the enabled engines form an ordered
fallback chain. The first engine is the primary; a line that fails on it is
retried on the next engine within one overall deadline.

## Supported engines

| Engine | Type | Key | Streaming |
|---|---|---|---|
| **OpenAI-compatible** | Any `/chat/completions` endpoint | Optional | Yes |
| **GigaChat** | Sber GigaChat API | Authorization key | Yes |
| **Ollama** | Local `/api/chat` server | No | Yes |
| **DeepL** | DeepL API | Yes | No |
| **Google Translate** | Public web endpoint | No | No |
| **Bergamot** | Offline local NMT | No | No |

OpenAI-compatible, GigaChat, and Ollama engines are **instruction-capable**: they
receive game notes, previous context, the translation style, and the
untrusted-text framing. DeepL, Google, and Bergamot are **plain-text** engines:
they receive only the recognized text and the language pair. Notes, context, and
style have no effect on them.

## Setting up a provider

Open **Translation** in settings. The default is the **DeepSeek** preset with the
`deepseek-flash` model and the `https://api.deepseek.com` endpoint.

### OpenAI-compatible / DeepSeek

Use the DeepSeek preset for the default endpoint, or choose **Generic** for any
OpenAI-compatible chat endpoint:

- **Base URL** — for example `https://api.deepseek.com` or a local server.
- **Model** — the model name the endpoint expects.
- **API key** — required by default. Disable **API key required** for a local
  endpoint that does not check credentials.
- **Stream** — show provisional text while the reply arrives.
- **Extra body** — optional JSON merged into the request for endpoints that need
  a vendor-specific field.

The DeepSeek preset disables the model's thinking mode. A generic endpoint gets
standard fields unless **Extra body** adds something.

### GigaChat

GigaChat is a separate engine with a fixed `https://api.giga.chat/v1` endpoint.
Paste the **authorization key** from the Sber console and choose a model:

- **GigaChat-2-Max** — the default; the best speed/quality balance in the
  reference tests.
- **GigaChat-3-Lightning** — the fastest, but it makes more semantic mistakes.
- **GigaChat-3-Pro**, **GigaChat-2-Pro**, **GigaChat-2**, **GigaChat-3-Ultra** —
  other available models; you can also enter a custom model name.

The key is exchanged for a short-lived OAuth token in memory and refreshed
automatically. The Russian Trusted Root CA is trusted only by the GigaChat
client; other providers keep the system trust store. GigaChat can stay in the
fallback chain together with an OpenAI-compatible engine. Without a key, only
the GigaChat attempt fails; capture, OCR, and other engines keep working. Free
tokens can occasionally answer much more slowly; the normal timeout and
fallback apply.

### Ollama

Choose **Ollama** and enter:

- **Host** — default `http://127.0.0.1:11434`.
- **Model** — required, for example `qwen2.5:3b`.
- **Stream** — enabled by default.

The settings panel can probe the server and list installed models. An
unreachable server is an ordinary engine failure: the line falls through to the
next engine. Ollama needs no key and can keep recognized text on the machine.

### DeepL

Enter a DeepL API key. Keys ending in `:fx` use the free host
(`api-free.deepl.com`); other keys use the pro host. DeepL receives the source
text and detected source language, but no context, notes, or style. Without a
key the engine fails and the line moves on.

### Google Translate

No key or settings are required. The public `translate.googleapis.com` text
endpoint is unofficial: it may rate-limit, change its response format, or stop
working. Such failures are normal engine failures and fall through the chain.

### Bergamot (offline)

Bergamot runs locally through a downloaded `translateLocally` sidecar. The
engine binary is not part of the Overglot distribution; download it from the
Translation page with **Download engine**. It is SHA-256 verified and installed
under the XDG data directory.

The catalog provides:

| Package | Pair | Size |
|---|---|---|
| `mozilla-translations-models-enru-v2.0` | English → Russian | about 46 MB |
| `mozilla-translations-models-jaen-v2.0` | Japanese → English | about 70 MB |

Japanese → Russian uses an internal pivot through English; there is no direct
package. One `ja→ru` request keeps both models resident and took 0.44–0.85 s per
warm line with about 1.6 GB RSS on the reference machine. Quality is
gist-level compared with a direct model.

The downloaded engine needs Qt 6, `libarchive.so.13`, glibc 2.34+, and
libstdc++ 12+; the validated target is Fedora 45 on x86_64. A deployment can
supply its own engine with `OVERGLOT_BERGAMOT_ENGINE`. Model packages are
checksum-verified and can be repaired or removed from the Translation page.

## Credentials

For the OpenAI-compatible engine, the key resolution order is:

1. `OVERGLOT_TRANSLATION_API_KEY`;
2. `DEEPSEEK_API_KEY` (legacy fallback);
3. `[translation.openai].api_key`.

The environment wins, and a blank environment value is ignored. DeepL uses
`[translation.deepl].api_key`. GigaChat uses its own key order:
`GIGACHAT_AUTH_KEY`, then `GIGACHAT_CREDENTIALS`, then
`[translation.gigachat].auth_key`. The generic and DeepSeek variables are never
sent to GigaChat. Keys are stored with owner-only permissions, masked in the UI,
and redacted from logs and errors.

If `api_key_required = true` and no key resolves, translation is disabled with an
actionable error while capture and OCR keep running. Set it to `false` for a
local endpoint.

## Engine chain and fallback

The Translation page shows the ordered chain. The first engine is **Primary**;
the others are fallbacks. Use **Add engine**, **Enable**, **Disable**, **Make
primary**, **Up**, and **Down** to edit it.

- Fallback is per request. A later line starts from the primary again; the chain
  never switches permanently.
- Every attempt for one line shares the overall translation timeout. A longer
  chain needs a larger timeout; a single-engine chain can keep the default.
- Each attempt checks the cache under its own engine identity first, so a
  fallback that already translated the line can answer without a request.
- The result is cached under the engine that served it.

## Prompt and context

For instruction-capable engines, Overglot sends:

- a system prompt: translate into the target language, output only the
  translation, preserve names and terminology, and treat the subtitle as data;
- a user message containing, in order:
  - game notes and glossary;
  - up to **Previous context lines** completed source→translation pairs;
  - the current line inside `<subtitle>…</subtitle>`.

The current subtitle is HTML-escaped inside the delimiter, so text that looks
like an instruction cannot close the wrapper or start a new prompt section. Game
notes and context are also delimited data. This is the prompt-injection
boundary; see [Privacy](privacy.md).

**Translation style** changes tone and vocabulary for instruction-capable
engines. It does not change the meaning, names, or target language. A style
change applies to subsequent lines and does not clear the cache.

**Game notes** are the place for character names, terminology, setting, and tone.
They are sent only to instruction-capable engines. They are stored in the game
profile.

A subtitle rendered on two physical lines is still one pipeline line and one
request. The source keeps its line break inside the subtitle.

## Streaming

With **Stream** enabled, OpenAI-compatible and Ollama engines forward content
deltas as provisional text. Only the cleaned final translation marks the line
ready and enters the cache.

- The overall timeout bounds the wait for the first content and every gap between
  chunks.
- An OpenAI-compatible stream is complete only after `[DONE]` or a final
  `finish_reason` of `stop`. Ollama is complete after `done: true`.
- A stream that ends early, stalls, or terminates with `length` or
  `content_filter` is a failure; partial text is not cached.
- Retries apply only to 429/5xx before content arrives. After content, a failure
  is final so text is not duplicated.
- A fallback's final translation replaces any provisional text from the failed
  attempt.

Plain-text engines return final text only.

## Cache

Translations are cached in two tiers: a hot in-memory layer (1,024 entries) and a
persistent redb store (20,000 entries) at
`$XDG_CACHE_HOME/overglot/translations.redb`. Exact hits are served without a
provider request.

The key includes:

- normalized source text;
- engine identity and model;
- source and target language;
- for instruction-capable engines, a fingerprint of the prompt, context options,
  and game notes.

Because context is part of the key, the cache is not a context-free phrasebook.
Changing the provider, model, languages, game notes, or context settings makes
older entries unreachable; switching back makes them available again. Switching
profiles or pausing does not clear the cache.

A fuzzy lookup runs after an exact miss for text of at least 20 characters with
at least 10 distinct trigrams. It requires 0.85 trigram containment and the same
full context; short or repetitive text is exact-only.

The cache contains recognized text and translations only. Delete
`translations.redb` at any time to remove it.

## Latency, timeout, and errors

Measured DeepSeek latency on 2026-11-26: **p50 748 ms, p95 1,297 ms, mean
882 ms** over 30 requests. The live overlay for a new English line appeared about
2.5–3 s after the line settled, including the settle window and OCR.

The default overall timeout is 5 seconds. On timeout, network error, 429, 5xx,
malformed JSON, or empty output, the attempt fails. 429 and 5xx get one bounded
retry with backoff and jitter; after that the chain continues. Output hygiene
strips code fences, labels, echoed wrappers, wrapping quotes, and trailing
explanations, and decodes HTML entities. Empty output is a failure, not a blank
overlay.

## Known limits

- DeepL, Google, and Bergamot ignore game notes, context, and style.
- Google's web endpoint is unofficial and may change.
- Bergamot supports only the published pairs: `en→ru` and `ja→ru` through
  `ja→en`.
- Streaming depends on the provider supporting SSE or Ollama's NDJSON format.
- Context is a simple list of previous pairs; there is no retrieval or
  summarization.

## Related pages

- [Configuration](configuration.md#translation) — every provider key and default.
- [Privacy](privacy.md) — what is sent and what stays local.
- [OCR](ocr.md) — how the source text is produced.
- [Performance](performance.md) — measured end-to-end latency.
