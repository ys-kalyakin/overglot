# Design

## Context

See `proposal.md` for motivation. The current pipeline already has one output-hygiene function for final text (`clean_output`) and one for streamed provisional text (`visible_partial_translation`) in `crates/overglot-translation/src/hygiene.rs`. The prompt escapes `&`, `<`, and `>` in the current subtitle before sending it, which is where provider-side escaping enters the answer. The app's translation cache is consulted before the provider, and its hits bypass both hygiene functions.

## Goals / Non-Goals

**Goals:**

- Normalize every translated string the player can see: final output, streamed partials, and cached hits.
- Preserve the existing untrusted-text boundary (`<subtitle>` escaping) and the plain-text panel.
- Keep the change inside the existing hygiene and pipeline paths, with no new dependency and no settings.

**Non-Goals:**

- Rendering HTML tags (`<i>`, `<br>`) or adding rich text to the overlay.
- Decoding references in OCR source text. OCR reads pixels and cannot produce entities; pending placeholders keep showing the recognized source unchanged.
- Invalidating or migrating the translation cache.

## Decisions

### Normalize in hygiene, not in the prompt or the renderer

Decoding in `clean_output` and `visible_partial_translation` covers every consumer (overlay, history, context lines) and keeps the prompt's delimiter protection intact. Removing the prompt escaping would reopen the `</subtitle>` injection case; decoding in the overlay renderer would leave cached text, history entries, and context lines dirty.

### Hand-written decoder with a fixed known set

A small scanner handles `&name;`, `&#NN;`, and `&#xHH;` references. Named references cover the characters dialogue actually uses: `amp`, `lt`, `gt`, `quot`, `apos`, `nbsp`, `mdash`, `ndash`, `hellip`, `laquo`, `raquo`, `lsquo`, `rsquo`, `ldquo`, `rdquo`. Unknown names stay untouched so a literal `&foo;` is not lost. Adding `html-escape` or a full HTML5 entity table would support hundreds of names that a game subtitle will not produce.

The decoder repeats to a fixed point (bounded) so it is idempotent: `&amp;lt;` becomes `&lt;` then `<`. This matters because cache hits run the same decoder over already-normalized entries; a single pass would make a double-escaped line render differently on its first display and on a later cache hit.

### Withhold an incomplete trailing reference in partials

A streamed delta can split `&gt;` into `&g` and `t;`. `visible_partial_translation` first decodes complete references, then drops a trailing `&` fragment when it is a prefix of a known name or a numeric reference, mirroring the existing partial `</subtitle>` hiding. A complete reference in a partial is shown immediately.

### Decode cache hits at the two lookup sites

`request_translation` and `pump_translations` hand cached text to `fill_line` without passing through `clean_output`. Normalizing there fixes entries written by earlier versions and is a no-op for entries written after this change, thanks to the fixed-point decoder. Clearing or versioning the cache was rejected: it would discard every cached translation to repair a subset of entries.

## Risks / Trade-offs

- **Legitimate entity-like dialogue is decoded** (for example a character says the literal string `&lt;`) → accepted; subtitle dialogue rarely contains literal references, and showing the character is the reported expectation.
- **A partial can briefly hide a trailing `&` that is not an entity** → the next delta or the final result restores it; the panel refreshes at most every 50 ms.
- **Exotic named references stay raw** → the table is one line to extend when a real case appears; unknown text is never dropped.
- **HTML tags remain visible** → out of scope; the panel is deliberately plain text, and the report is about character references.
