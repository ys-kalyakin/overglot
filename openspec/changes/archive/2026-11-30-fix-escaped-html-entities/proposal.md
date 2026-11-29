# Proposal

## Why

Providers occasionally return the translation with HTML character references intact — `&gt;`, `&lt;`, `&amp;`, `&quot;`, `&#39;`, and similar. The prompt already HTML-escapes the current subtitle (`&`, `<`, `>`) so it cannot close the `<subtitle>` delimiter, and some models preserve that escaping in their answer. The overlay and the history reader render plain text, so the player sees the raw reference instead of the character it stands for.

## What Changes

- Decode HTML character references in translated text during output hygiene: named references for the characters that appear in dialogue (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`, `&nbsp;`, common typographic references such as `&mdash;`, `&hellip;`, `&laquo;`, `&raquo;`, `&lsquo;`, `&rsquo;`, `&ldquo;`, `&rdquo;`) and numeric references (`&#39;`, `&#x27;`).
- Leave unknown or malformed references unchanged instead of dropping text.
- Apply the same decoding to streamed partial translations. A trailing incomplete reference (for example a split `&g` from `&gt;`) is withheld from the provisional text until it completes, mirroring how a partial `</subtitle>` is already hidden.
- Decode cached translations when they are served, so entries written before this change no longer show escaped text after a cache hit. No cache invalidation and no provider request.
- Keep the panel plain text: this change does not add HTML rendering, rich-text formatting, or tag stripping. The overlay still shows no markup.

No configuration keys, settings, or provider request changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `translation`: "Translation output hygiene" now covers decoding HTML character references in final and streamed translation text, including cached entries from earlier versions.

## Impact

- `crates/overglot-translation/src/hygiene.rs`: decoder, final-output normalization, streamed-partial normalization and incomplete-reference withholding.
- `crates/overglot-app/src/pipeline/state.rs`: normalize text served from the translation cache before it is displayed.
- Tests: unit tests in `hygiene.rs`, integration tests in `crates/overglot-translation/tests/hygiene.rs`, a pipeline test for a legacy cached entry.
- Docs: `docs/translation.md` output-hygiene section.
- No new dependencies, no data-store schema change, no user-visible settings.
