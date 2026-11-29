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

## Verification

Run `cargo check --workspace` and `cargo test --workspace` after Rust changes.
Keep `cargo fmt` output clean.
