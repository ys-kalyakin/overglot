# Proposal

## Why

Translation currently always uses one neutral localization voice. Games differ sharply in tone — a crime drama, a fantasy epic, and a military shooter should not read the same in Russian — and the user has no way to ask the model for a genre-appropriate register. A small, curated set of style presets gives that control without exposing free-form prompt editing.

## What Changes

- Add a per-profile `translation_style` setting with a built-in preset list; `neutral` is the default and preserves today's behavior.
- Add these presets (id — Russian label — intended genre):
  - `neutral` — Нейтральный — natural game localization, no marked genre tone.
  - `gangster` — Гангстерский — crime drama, street slang, informal threats.
  - `fantasy` — Фэнтези — epic fantasy, elevated and archaic diction.
  - `sci-fi` — Sci-fi / киберпанк — futuristic, technical, restrained.
  - `horror` — Хоррор — tense, ominous, terse.
  - `military` — Военный — terse radio commands and tactical vocabulary.
  - `historical` — Исторический — period-flavored, formal, no modern slang.
  - `anime` — Аниме / JRPG — expressive, energetic, natural forms of address.
  - `comedy` — Комедийный — ironic, punchy, without invented jokes.
  - `noir` — Нуар / детектив — hardboiled, cynical, atmospheric.
  - `western` — Вестерн — plainspoken frontier register.
  - `post-apocalyptic` — Постапокалипсис — gritty survivalist register.
  - `superhero` — Супергеройский — brisk comic-book register.
  - `steampunk` — Стимпанк — ornate Victorian-industrial language.
- Apply the selected style through a built-in instruction in the translation system prompt. Style SHALL affect tone and wording only; it SHALL NOT override the rules that output is translation-only, that names and game notes are preserved, and that `<subtitle>` content is untrusted text.
- Keep style out of free-form user input for now: presets are fixed, reviewed instructions. A custom style field is explicitly out of scope.
- Persist the style in the active game profile (`[general] translation_style`). New profiles inherit the global default, and the global config keeps that default. Missing values load as `neutral`, so the configuration version does not change.
- Make the style part of the translation prompt identity, so cache entries for different styles do not collide; switching styles or profiles does not clear the cache, and switching back can reuse earlier entries.
- Add a **Стиль перевода** card to the Translation settings page with a labelled dropdown and a one-line description of the selected preset.
- Apply a changed style to subsequent translations without restarting; a profile switch applies that profile's style through the existing profile reset.

Out of scope:

- Free-form style instructions or a user-editable system prompt.
- Per-line or per-character style overrides, and automatic genre detection from the game.
- Style-specific glossaries, overlay appearance changes, or extra provider requests.
- Translating the source into a different language or adding content that the source does not imply.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `translation`: Add a configurable style preset to prompt construction, with fixed instructions, a neutral default, untrusted-text rules preserved, and style-aware cache identity.
- `app-settings`: Add the per-profile translation-style control, persistence, default behavior, validation/fallback, and live application.
- `game-profiles`: Add translation style to the fixed set of per-game overrides, profile creation/duplication/restart behavior, and migration defaults.

## Impact

- **Domain:** a new `TranslationStyle` enum in `overglot-core` with stable kebab-case ids and a `neutral` default.
- **Prompt/cache:** `overglot-translation` prompt construction gains the style instruction; the existing prompt fingerprint automatically separates cache entries by style, with tests proving it.
- **Settings:** `overglot-settings` adds `general.translation_style` to the global defaults and profile files; old profiles without the key load as `neutral`.
- **Runtime/UI:** `overglot-app` adds the Translation-page card, threads the style through `PipelineConfig`, and reloads the translation client/pipeline when the style changes. Profile switches use the existing reset path.
- **Persistence:** profile TOML gains one optional field; config and profile version numbers stay unchanged, and the setting is written with the existing owner-only atomic save.
- **Docs:** README configuration example, `docs/settings.md`, and relevant usage guidance.
- **Unchanged:** provider endpoint/model/credentials, context sizing, streaming, OCR, capture, overlay rendering, setup checklist, and cache clearing semantics.
