# Tasks

## 1. Site scaffold

- [x] 1.1 Create `docs/book/en` and `docs/book/ru` with `book.toml`, `SUMMARY.md` listing the 16 pages from design.md in identical order, and a placeholder page for every summary entry. Verify both `SUMMARY.md` files list the same paths and every listed file exists.
- [x] 1.2 Add `docs/book/landing/index.html` and the two `lang-switch.js` copies. Verify the landing page has working relative `en/` and `ru/` links and the two scripts are byte-identical.
- [x] 1.3 Add `scripts/check-docs-parity.sh` and `scripts/build-docs.sh`, add `docs/book/site/` and each book's `book/` output to `.gitignore`, and run the build script with mdBook 0.5.4. Verify `docs/book/site/index.html`, `site/en/index.html`, and `site/ru/index.html` exist and the parity check passes.
- [x] 1.4 Confirm the generated HTML includes mdBook's theme picker with a dark default theme and loads `lang-switch.js` on both editions. Verify by grepping the built pages for the theme list and script tag.

## 2. Publication workflow

- [x] 2.1 Add `.github/workflows/docs.yml` with the documented path triggers, pinned `mdbook-version: 0.5.4`, build and deploy jobs, Pages permissions, and `pages` concurrency. Verify the YAML parses and `scripts/build-docs.sh` passes as the workflow's build step.
- [x] 2.2 Add `docs/book/README.md` with local build/preview commands and the one-time GitHub Pages source setting. Verify every command in it runs as written from the repository root.
- [x] 2.3 Verify the workflow triggers only for documentation sources, both README files, the docs scripts, and the workflow itself, and that the deploy job is skipped for pull requests.

## 3. User guide content

- [x] 3.1 Write `index.md` and `installation.md` in both editions. Verify both books build, the pages link to the published guide and releases correctly, and release-archive and source-build commands match `README.md` and `packaging/README.md`.
- [x] 3.2 Write `first-run.md` and `usage.md` in both editions. Verify the setup checklist, setup completion behavior, commands, and dialogue modes match `docs/usage.md`, the i18n catalog labels, and the current README.
- [x] 3.3 Write `profiles.md` and `settings.md` in both editions. Verify profile fields, switching paths, settings pages, tray actions, auto-save, and single-instance behavior match the code and `docs/settings.md`.
- [x] 3.4 Write `configuration.md` in both editions. Verify every key, default, path, and migration note matches the current config schema and the README config example.
- [x] 3.5 Write `overlay.md` and `history.md` in both editions. Verify panel and in-place modes, placement values, appearance controls, KWin exclusion, and history reader controls match `docs/overlay.md` and the README.
- [x] 3.6 Write `region-picker.md` and `capture.md` in both editions. Verify picker controls, cutouts, portal permission flow, monitor changes, scaling, CPU budget, and reconnect behavior match `docs/region-picker.md` and `docs/capture.md`.
- [x] 3.7 Write `translation.md` and `ocr.md` in both editions. Verify provider presets, credentials, streaming, cache, styles, OCR models, noise filters, custom regexes, and tuning values match `docs/translation.md`, `docs/ocr.md`, and the code.
- [x] 3.8 Write `privacy.md`, `performance.md`, and `troubleshooting.md` in both editions. Verify the data-flow boundary, local artifacts, measured numbers, and every troubleshooting entry match the README, `docs/security.md`, and `docs/performance.md`.
- [x] 3.9 Review every translated page against its English counterpart and the Russian UI catalog. Verify matching headings, links, commands, and config keys, with Russian labels taken from `crates/overglot-i18n/src/catalog.rs`.

## 4. README and repository links

- [x] 4.1 Rewrite `README.md` as the English landing page and add `README.ru.md` with equivalent content. Verify both start with the cross-language link, link to the published guide, and contain the same requirements, install commands, privacy boundary, limitations, and license.
- [x] 4.2 Remove the superseded user-facing `docs/*.md` files and update references in `SECURITY.md`, `packaging/README.md`, and `crates/overglot-ocr/data/README.md`. Verify `rg` finds no references to the removed paths.
- [x] 4.3 Verify every link in both READMEs and both books resolves: repository-relative links point to existing files, GitHub links use the correct repository, and guide links use `https://ys-kalyakin.github.io/overglot/`.

## 5. Integration and publication

- [x] 5.1 Run `scripts/check-docs-parity.sh` and `scripts/build-docs.sh` from a clean checkout; verify both editions build without missing-page warnings and the assembled site has no `docs/spikes` or internal notes.
- [x] 5.2 Serve `docs/book/site` locally and check the root language redirect, a deep-page language switch, theme persistence after reload, and layout at a narrow viewport. Verify the selected language and theme survive navigation.
- [ ] 5.3 Set the repository Pages source to GitHub Actions, push to `main`, and verify the workflow deploys. Check the live `/overglot/en/`, `/overglot/ru/`, and root URLs, including CSS/JS assets and search.
- [x] 5.4 Run `cargo fmt --all --check`, `cargo check --workspace`, and `cargo test --workspace` to confirm the documentation-only change leaves the Rust workspace unchanged.

## Workflow follow-up

- Archive the change with `openspec-archive-change` after the deployed site and both READMEs are reviewed.
