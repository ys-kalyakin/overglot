# Proposal

## Why

Translation is hard-wired to a single OpenAI-compatible chat-completions provider. Users who play offline, want zero-cost translation, or prefer a dedicated service cannot choose anything else: a local offline engine, Google Translate, Ollama, or DeepL cannot be selected at all. The engine must become a first-class setting with its own per-type configuration, and any engine must be usable as the only translator — with an optional automatic fallback to the next configured engine when the primary fails.

## What Changes

- Introduce translation engine types: `openai` (the existing OpenAI-compatible endpoint), `bergamot` (offline NMT running locally), `google` (Google Translate web service), `ollama` (a local Ollama server), and `deepl` (the DeepL API). The type list is extensible; adding a future type does not change the others.
- Each engine type carries its own persisted settings block. Switching the active engine does not discard other engines' settings, so the user can move between engines without re-entering configuration.
- The active engine is a deliberate user choice. A single engine is a valid configuration — for example offline-only translation with Bergamot and no network access at all.
- Add an optional fallback chain: the user orders the enabled engines, the first is primary, and when a line fails on one engine the same recognized line is retried against the next engine within an overall per-line deadline. With one enabled engine the chain has one step and behavior is exactly today's.
- Instruction-capable engines (`openai`, `ollama`) keep the existing prompt pipeline: context lines, game notes, style presets, streaming, and untrusted-text framing. Plain-text engines (`bergamot`, `google`, `deepl`) translate the recognized text as-is; context lines, style presets, and streaming do not apply to them.
- Cache entries are produced and reused under the engine identity that created them (engine type plus that engine's settings identity). Switching engines back and forth keeps both entry sets reachable without clearing the store; the fuzzy-similarity lookup keeps operating per translation context.
- An engine that cannot translate the configured language pair reports an unsupported-pair failure; in a chain this triggers the next engine, as the only engine it is an actionable error.
- Add diagnostics: which engine served each line, fallback attempt counts, per-engine failure reasons, and reachability state for local engines (Ollama server reachable, Bergamot models installed).
- Add Bergamot model-package management (download, repair, removal) mirroring the existing OCR model management; translation is disabled with an actionable error while required models are missing.
- Privacy: recognized text is already sent to the configured cloud provider; selecting `google` or `deepl` adds those third-party services as recipients when the user enables them. Requests remain text-only — no image data leaves the machine.
- **BREAKING** (configuration): the `[translation]` section is restructured from an `openai`-only block to per-engine blocks with an engine order; existing configurations migrate to the `openai` engine as the primary, so default behavior does not change.

Out of scope:

- Load balancing, traffic splitting, or per-request engine choice; fallback is per request with no automatic permanent switchover.
- Custom user-trained models, quality tuning, or pivot translation through intermediate languages.
- Engine auto-discovery or any service not explicitly configured by the user.
- Offline pairs without an available Bergamot model package.

## Capabilities

### New Capabilities

(none)

### Modified Capabilities

- `translation`: the configurable-provider requirement becomes engine-type based — selectable engine kinds, per-kind request behavior, instruction-capable versus plain-text engines; the bounded-failures requirement gains the fallback chain bounded by an overall per-line deadline; the cache requirements gain engine-keyed identity without store clearing on engine switch; diagnostics gain engine and fallback counters.
- `app-settings`: the Translation settings page gains engine-type selection with per-engine settings panels, fallback-chain ordering, and Bergamot model management; the existing provider settings persist as the `openai` engine's settings, and credential handling extends to the DeepL key.

## Impact

- **New components:** engine implementations for `bergamot`, `google`, `ollama`, `deepl` behind the existing `Translator` trait, plus an engine dispatcher that owns the fallback chain. The Bergamot binding (FFI, bundled binary, or sidecar) is a design decision.
- **Affected code:** `crates/overglot-core` (engine-kind descriptor, DeepL credential handling), `crates/overglot-translation` (engine dispatch, cache key identity), `crates/overglot-settings/src/config.rs` (per-engine configuration blocks, migration), `crates/overglot-app/src/settings_ui/pages.rs` (Translation page), documentation under `docs/`.
- **Dependencies:** DeepL and Google through the existing HTTP stack; Ollama through local HTTP; Bergamot adds a runtime dependency or a model-package download path analogous to OCR models.
- **Privacy:** the published guarantee stays text-only requests; the set of possible text recipients grows to the cloud engines the user explicitly enables.
- **Unchanged:** capture, OCR, frame gating, dialogue scheduling, the cache store semantics (redb, eviction, fuzzy lookup), overlay rendering, and the default DeepSeek-based configuration.
