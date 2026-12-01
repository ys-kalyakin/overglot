# Project instructions

Overglot is a Rust workspace for a KDE Plasma Wayland subtitle overlay.

## Documentation

User-facing docs are bilingual. Update both editions together:

- `README.md` and `README.ru.md`
- `docs/book/en/src/` and `docs/book/ru/src/`

Russian UI labels live in `crates/overglot-i18n/src/catalog.rs`.

## Verification

After Rust changes:

```sh
cargo fmt --all --check
cargo check --workspace
cargo test --workspace
```

After documentation changes:

```sh
scripts/check-docs-parity.sh
scripts/build-docs.sh
```

Do not commit local tooling or scratch files: `.opencode/`, `.agents/`,
`spikes/`, `docs/spikes/`.
