# Project instructions

## Rust navigation and refactoring

The `rust-analyzer` MCP server is configured in `.opencode/opencode.jsonc`.
Prefer its tools over text search or full builds for symbol-level work:

- `rust_analyzer_diagnostics` — errors and warnings for one file, before and
  after edits.
- `rust_analyzer_definition` / `rust_analyzer_references` — trace a symbol
  across the workspace.
- `rust_analyzer_rename` — renames a symbol. It does not change files: apply
  the returned edits yourself and handle file renames reported under
  `file_operations`. It fails until rust-analyzer has finished loading the
  workspace.
- `rust_analyzer_symbols` / `rust_analyzer_hover` — inspect a file's structure
  or a symbol's type without reading the whole file.
- `rust_analyzer_code_actions` / `rust_analyzer_format` — quick fixes and
  formatting.

Positions are 0-based lines and characters. If the server starts in the wrong
directory, call `rust_analyzer_set_workspace` with the repo root first.

Use `rg`/`grep` for plain text: docs, configs, string literals, and generated
output. Use `cargo check` / `cargo test` for final verification, not as the
first way to locate a symbol.

## Documentation

User-facing documentation is part of the behavior change, not follow-up work.
Update both language editions in the same change whenever you touch CLI
commands, UI labels, settings, config keys or defaults, capture/OCR/translation
behavior, privacy, performance numbers, or limitations:

- `README.md` and `README.ru.md` — landing pages.
- `docs/book/en/src/` and `docs/book/ru/src/` — the bilingual guide (16 pages,
  same order in both `SUMMARY.md` files).
- Russian UI labels must match `crates/overglot-i18n/src/catalog.rs`.

Before finishing, run `scripts/check-docs-parity.sh` and
`scripts/build-docs.sh` (mdBook 0.5.4). Keep `docs/*.md` for internal notes
only; user-facing docs live in the book.

## Verification

Run `cargo check --workspace` and `cargo test --workspace` after Rust changes.
Keep `cargo fmt` output clean.
