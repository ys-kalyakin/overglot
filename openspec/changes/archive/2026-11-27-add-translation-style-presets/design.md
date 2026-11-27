# Design

## Context

See `proposal.md` for motivation. Today the translation system prompt is a fixed neutral localization instruction built by `PromptBuilder` in `overglot-translation`. The prompt is also the cache identity: `cache_key` hashes the exact generated messages, so any prompt change separates cache entries without clearing the journal. The active game profile already owns languages, game notes, and advance mode through `GeneralConfig`, and profile switches reset the dialogue session while preserving the cache.

The change touches the domain enum, TOML parsing, prompt construction, the pipeline configuration, runtime reload rules, and the settings UI. It does not change the provider protocol, context sizing, streaming, or cache storage format.

## Goals / Non-Goals

**Goals:**

- Add one reviewed, typed style setting per game profile with a `neutral` default.
- Keep the translation-only, terminology-preservation, and untrusted-subtitle rules stronger than any style instruction.
- Make style part of the prompt identity so cached results never cross styles.
- Apply style changes and profile switches without restarting the app.
- Keep existing neutral configurations and cache entries valid after upgrade.

**Non-Goals:**

- Free-form style text or user-edited system prompts.
- Per-line style, automatic genre detection, or style-specific glossaries.
- Changing provider payloads, streaming behavior, or cache storage schema.
- Translating into another language or enriching content beyond the source.

## Decisions

### 1. A typed `TranslationStyle` enum in `overglot-core`

Add `TranslationStyle` next to the other domain translation types:

- Variants: `Neutral`, `Gangster`, `Fantasy`, `SciFi`, `Horror`, `Military`, `Historical`, `Anime`, `Comedy`, `Noir`, `Western`, `PostApocalyptic`, `Superhero`, `Steampunk`.
- `Default` is `Neutral`.
- Serde uses kebab-case (`sci-fi`, `post-apocalyptic`) so profile TOML is readable and stable.
- `as_str`, `Display`, and `FromStr` provide the same stable ids for parsing and diagnostics.
- `ALL` exposes the ordered preset list for the UI and tests.

Rationale: the setting is domain configuration shared by `overglot-settings`, `overglot-translation`, and `overglot-app`. Keeping the enum in core avoids a settings-to-translation dependency or untyped strings. Russian labels and descriptions stay in the settings UI; model-facing instructions stay in the translation crate, so presentation and prompt text do not leak into the domain.

Alternative considered: a string field in the profile. Rejected because unknown values would spread through the pipeline and the UI list would have no single source of truth.

### 2. Per-profile persistence without a version bump

Add `translation_style: TranslationStyle` to `GeneralConfig`, which is already the per-profile block copied by `Profile::from_config` and applied by `Profile::apply_to`. Profile files gain:

```toml
[general]
translation_style = "neutral"
```

`RawGeneral` and `RawProfileGeneral` parse the string with `TranslationStyle::from_str`. An unknown value produces the existing configuration warning and falls back to `neutral`. Because the raw structs already use `#[serde(default)]`, an older profile without the key loads as `neutral`; the configuration and profile version numbers stay unchanged.

The global `config.toml` keeps its own `[general]` values as defaults for newly created profiles, matching languages and game notes. Changing the style in the active profile updates only that profile, not the global defaults.

Alternative considered: a global style for all games. Rejected by the user because tone is game-specific and the profile already owns the same kind of per-game context.

### 3. Style is a constrained addition to the system prompt

`PromptBuilder` takes the style in its constructor: `PromptBuilder::new(max_context_lines, min_context_chars, style)`. A required parameter prevents the cache-key builder and the provider request from accidentally using different styles.

For `Neutral`, no extra text is added, so the current prompt and all existing neutral cache entries remain byte-for-byte valid. For every other style, the system prompt keeps the existing rules and appends:

```text
Translation style — <English style name>:
<instruction>

Apply this style to tone, word choice, and sentence rhythm only. Preserve the
meaning, facts, character names, and terminology. Do not add jokes, threats,
slang, or details that the source does not imply.
```

The style block is placed after the base rules but before the user message. The base rules still say that output is translation-only and that everything inside `<subtitle>` is untrusted text, so a stylistic instruction cannot weaken the security boundary.

### 4. Style catalog

The instruction text is built into `overglot-translation` and selected by the enum. The UI labels and short descriptions are Russian because the settings window is Russian.

| id | UI label | Intended genre | Prompt instruction summary |
| --- | --- | --- | --- |
| `neutral` | Нейтральный | Any game; default | No extra instruction; current natural localization behavior. |
| `gangster` | Гангстерский | Crime drama, open-world crime | Crime-drama voice: street slang, informal address, clipped sentences, undercurrent of threat; no added slurs or escalated profanity. |
| `fantasy` | Фэнтези | Epic fantasy, souls-like, high fantasy | Elevated literary diction, archaic constructions where the target language allows, epic cadence, consistent invented terms. |
| `sci-fi` | Sci-fi / киберпанк | Space opera, cyberpunk, futuristic | Concise technical language, precise terminology, restrained emotion, futuristic compounds; cyberpunk may use street-tech slang and corporate jargon. |
| `horror` | Хоррор | Survival horror, dark mystery | Tense ominous register, short sentences, unsettling word choices, restraint; no added gore or events. |
| `military` | Военный | Tactical shooters, war games | Terse radio style: commands, abbreviations, tactical vocabulary; no invented units or orders. |
| `historical` | Исторический | Medieval, period drama, alternate history | Period-flavored formal address and older vocabulary; no modern slang. |
| `anime` | Аниме / JRPG | Anime games, JRPGs, visual novels | Expressive energetic dialogue, emotional emphasis, natural honorifics and forms of address. |
| `comedy` | Комедийный | Satire, looter-shooters, comedic adventure | Comedic ironic register with punchy timing; preserve the original joke, invent no new jokes or meta-commentary. |
| `noir` | Нуар / детектив | Detective, neo-noir, crime mystery | Hardboiled prose: cynical, atmospheric, understated, short vivid sentences. |
| `western` | Вестерн | Frontier, outlaw, Western | Plainspoken, laconic, slightly rough frontier vocabulary and period idiom. |
| `post-apocalyptic` | Постапокалипсис | Wasteland, survival, dystopia | Gritty survivalist register: worn-down, cynical, practical, scavenger and wasteland vocabulary. |
| `superhero` | Супергеройский | Comic-book superhero action | Brisk confident comic-book register, snappy dramatic lines, occasional one-liners that fit the source. |
| `steampunk` | Стимпанк | Victorian-industrial, alternate history | Ornate Victorian-industrial language: formal courtesy, mechanical vocabulary, measured cadence. |

The catalog is compiled in, not user-editable. Adding a style later means adding an enum variant, an instruction, a UI label/description, and tests; existing profile values remain valid.

### 5. Cache identity does not change shape

`cache_key` already hashes the generated messages, and code review confirms the style text enters that hash through the system message. No `CacheKey` field or persistent-journal format change is needed. Tests will assert that identical text under two styles produces different keys and that `neutral` retains the current prompt fingerprint. The journal is never cleared by a style change, and switching back to a previous style can reuse its entries.

Alternative considered: add a `style` field to `CacheKey`. Rejected because it would require a cache-format migration for no behavioral gain; the prompt fingerprint already covers the complete instruction.

### 6. Live application through the existing reload path

- `PipelineConfig` gains `translation_style`; `Pipeline::with_cache` and `Pipeline::settings_changed` construct the prompt with it.
- `runtime::pipeline_config` copies `config.general.translation_style`.
- `runtime::load_translation` constructs the translator prompt with the same value.
- `runtime::on_settings_changed` treats a style change as a translation change, which stops the idle pipeline and recreates the translation client; the pipeline is rebuilt with the new prompt. No app restart is required.
- Profile switches already reset the pipeline and reapply `GeneralConfig`; style follows automatically. In-flight requests from the previous profile are discarded by the existing session-generation rules.

### 7. Settings UI

Add a **Стиль перевода** card to the Translation page after the language/context card and before game information. It contains:

- A `ComboBox` listing all `TranslationStyle::ALL` entries by Russian label.
- A one-line description of the selected style.
- Help text explaining that the style changes tone only, applies to the active profile, and that `neutral` keeps literal localization.

Selecting a value edits `config.general.translation_style` through the normal draft/auto-save flow, which persists to the active profile. No custom text field is added. The page remains usable at the minimum window width because the combo and description wrap vertically.

## Risks / Trade-offs

- **The model invents content to satisfy a style** → every non-neutral instruction is paired with an explicit no-invention constraint, and the base prompt keeps translation-only rules first.
- **A style conflicts with game notes or names** → the terminology-preservation rule remains in the base prompt and is exercised by prompt tests for a non-neutral style.
- **A mid-session style change interrupts in-flight work** → the translation client is recreated, so in-flight results are cancelled rather than retargeted; subsequent requests use the new style. This avoids displaying a translation produced under a mismatched prompt.
- **Neutral prompt drift invalidates old cache entries** → neutral adds no text and a regression test pins the neutral system prompt to the current wording.
- **The preset list feels too large** → labels are short, the selected style has a description, and `neutral` remains the default.
- **Sci-fi and cyberpunk share one preset** → combining them keeps the list manageable; they can be split later as a separate change without invalidating other styles.
- **Unknown or manually edited values** → parsing warns and falls back to `neutral`, consistent with other invalid settings.

## Migration Plan

No data migration is required. Existing global configs and profiles without `translation_style` load as `neutral`, and the first save writes the field. Existing neutral cache entries remain reachable because the neutral prompt is unchanged. Rollback is safe: older builds ignore the new TOML key and continue using their neutral prompt; cache entries written under non-neutral styles are simply unreachable until a style-aware build is restored.

## Open Questions

None.
