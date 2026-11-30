# Proposal

## Why

Overglot is being prepared for a public GitHub release. Its user documentation is
currently English-only technical notes under `docs/`, while the README carries
the full manual inline. Russian-speaking users — the default interface language —
have no Russian guide, and there is no browsable documentation site where readers
can choose a language and a light or dark theme. A public project needs a
discoverable, maintainable, bilingual user guide published on GitHub Pages.

## What Changes

- Add an mdBook user guide in English and Russian under `docs/book/{en,ru}`,
  covering installation, first run, playing, profiles, settings, overlay, region
  picker, capture, translation, OCR, privacy, performance, and troubleshooting.
- Reuse and rewrite the existing user-facing material from `docs/*.md` and the
  README; exclude internal spike reports and implementation notes from the
  published site.
- Publish both books to GitHub Pages with a new `.github/workflows/docs.yml`:
  build on pull requests, deploy `main`.
- Add a landing page that opens the remembered or browser language, and a
  language selector on every docs page that keeps the current page.
- Keep mdBook's built-in theme picker (light and dark themes), with the dark
  theme preferred by default.
- Restructure `README.md` as a concise English project landing page and add
  `README.ru.md`, each linking to the other and to the documentation site.
- Add a structural parity check so both languages keep the same pages and
  `SUMMARY.md` order.

## Capabilities

### New Capabilities

- `documentation-site`: bilingual user guide sources, language and theme
  selection, GitHub Pages publication, and dual-language README entry points.

### Modified Capabilities

None. Application behavior and configuration are unchanged.

## Impact

- New `docs/book/en`, `docs/book/ru`, `docs/book/landing`, and shared build
  assets.
- New `.github/workflows/docs.yml`; no change to the application CI workflow.
- `README.md` rewrite, new `README.ru.md`, and link updates in `SECURITY.md`,
  `packaging/README.md`, and remaining `docs/` sources.
- mdBook is a CI-only tool; no Rust dependencies, runtime code, or config schema
  change.
- GitHub Pages must be switched to the "GitHub Actions" source once in the
  repository settings; the canonical site path is
  `https://ys-kalyakin.github.io/overglot/`.
