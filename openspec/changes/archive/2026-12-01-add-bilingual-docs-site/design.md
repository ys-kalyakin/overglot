# Design

## Context

The repository has no site generator, no documentation workflow, and no Russian
README. User-facing content is spread across `README.md` and ten English files
under `docs/`; `docs/pipeline.md` and `docs/spikes/` are internal engineering
notes. The Rust workspace has no Node.js or Python tooling, and the application
already ships complete Russian and English interface catalogs, whose labels are
the source of truth for documentation terminology.

The published site is a GitHub project page, so it lives under the
`/overglot/` path: `https://ys-kalyakin.github.io/overglot/`.

## Goals / Non-Goals

**Goals:**

- One user guide, two complete language editions, both buildable from the repo.
- A site that opens in the reader's language and lets them switch on any page.
- Light and dark theme choice with a dark default.
- Reproducible CI builds and deployment only from `main`.
- README entry points in both languages that lead to the guide.

**Non-Goals:**

- Translating the Rust source comments, internal specs, or spike reports.
- Versioned documentation for old releases, custom domains, analytics, or
  search beyond mdBook's built-in per-book search.
- Screenshots or video assets; none are available yet, and the guide must read
  correctly without them.
- Changing application behavior, configuration keys, or UI strings.

## Decisions

### mdBook with two independent source trees

Use mdBook 0.5.4 and keep `docs/book/en/src` and `docs/book/ru/src` as separate
books, each with its own `SUMMARY.md`. A language switch maps the current page
path to the other tree.

Alternatives considered:

- `mdbook-i18n-helpers` / gettext: avoids duplicated prose, but adds a
  translation-catalog toolchain and still needs custom language-switch UI. With
  two human-maintained editions, editing Markdown directly is simpler.
- MkDocs Material or VitePress: better out-of-the-box i18n, but add Python or
  Node to a Rust-only build. mdBook is a single pinned binary and supplies the
  theme picker.

The cost is duplicated structure. `scripts/check-docs-parity.sh` compares the
ordered page list in both `SUMMARY.md` files, checks that every listed page
exists, and verifies the two language-switch scripts are identical. CI runs it
before building.

### Book layout and build

```text
docs/book/
  en/
    book.toml
    lang-switch.js
    src/
      SUMMARY.md
      index.md
      ...
  ru/
    book.toml
    lang-switch.js
    src/
      SUMMARY.md
      index.md
      ...
  landing/
    index.html
```

Each `book.toml` sets `language`, the GitHub repository URL, the edit URL
template, `additional-js = ["lang-switch.js"]`, `site-url = "/overglot/<lang>/"`,
`default-theme = "navy"`, and `preferred-dark-theme = "navy"`. mdBook's built-in
theme picker then provides Auto, Light, Rust, Coal, Navy, and Ayu, and remembers
the choice in local storage.

`scripts/build-docs.sh` builds both books, assembles
`docs/book/site/en`, `docs/book/site/ru`, copies the landing page to
`docs/book/site/index.html`, and writes `.nojekyll`. CI and local previews use
the same script, so the deployed layout is reproducible. `docs/book/site/` is
ignored by Git.

The landing page uses relative `en/` and `ru/` links so it works on the project
path and on a future custom domain. Its script reads
`overglot-docs-lang`, then `navigator.language`, defaults to English, and
redirects; the two links remain usable without JavaScript.

`lang-switch.js` runs in both books and inserts a link into mdBook's
`.right-buttons` bar. It detects the current language from the `/en/` or `/ru/`
path segment, rewrites that segment for the target language, preserves the page,
query, and hash, and stores `overglot-docs-lang` on click. The file is
duplicated per book because mdBook resolves `additional-js` inside the book
root and writes the resource path into the output; the parity check keeps the
copies equal.

### User-guide page set

Both editions contain these pages in this order:

| Page | Source material |
|---|---|
| `index.md` | README introduction, feature summary, target environment, status |
| `installation.md` | README release install, build prerequisites, `packaging/README.md` |
| `first-run.md` | `docs/usage.md` first run, README setup checklist and lexicon download |
| `usage.md` | `docs/usage.md` playing, dialogue modes, backlog, commands |
| `profiles.md` | README game profiles, `docs/settings.md` profile and style sections |
| `overlay.md` | `docs/overlay.md`, README overlay configuration and placement |
| `history.md` | README translation history, `docs/settings.md` reader controls |
| `region-picker.md` | `docs/region-picker.md` |
| `settings.md` | `docs/settings.md` pages, tray, auto-save, single instance |
| `configuration.md` | README config schema and defaults, path table, migrations |
| `translation.md` | `docs/translation.md` providers, keys, streaming, cache, styles |
| `ocr.md` | `docs/ocr.md` models, filters, custom regexes, tuning |
| `capture.md` | `docs/capture.md` permissions, monitor changes, scaling, CPU, reconnect |
| `privacy.md` | README Privacy, `docs/security.md` data flow and local artifacts |
| `performance.md` | `docs/performance.md` measured numbers and CPU budget |
| `troubleshooting.md` | `docs/usage.md` troubleshooting, limitations |

Content rules:

- Published pages describe user-visible behavior only; algorithm and benchmark
  derivations stay in the repository. `docs/pipeline.md`, `docs/spikes/`, and
  `docs/performance.md` measurement logs are not copied into the book.
- English pages use the English interface labels; Russian pages use the Russian
  labels. A first-run note explains that labels follow the selected interface
  language.
- Terminology matches `crates/overglot-i18n/src/catalog.rs`: «Поверх текста»
  (In place), «Панель» (Panel), «Снизу/Сверху/Поверх/Вручную»
  (Below/Above/Overlay/Manual), «Запросить захват» (Request capture),
  «Выбрать на экране…» (Select on screen…), «История перевода»
  (Translation history), «Игровой монитор» (Game monitor).
- Commands, paths, config keys, and defaults are copied exactly from the code
  and current README; no new options are documented.
- Internal Markdown links stay relative within a book; links to repository files
  use absolute GitHub URLs so they resolve from the published site.

After the book sources are complete, remove the superseded user-facing
`docs/*.md` files (`usage`, `settings`, `overlay`, `ocr`, `capture`,
`translation`, `region-picker`, `performance`, `security`) and update the
references in `SECURITY.md`, `packaging/README.md`, and
`crates/overglot-ocr/data/README.md`. `docs/pipeline.md` remains as an internal
engineering note outside the published guide.

### README entry points

`README.md` becomes the English GitHub landing page and `README.ru.md` its
Russian equivalent. Both start with `[English](README.md) | [Русский](README.ru.md)`
and link to the published guide. The body is shortened from the current manual
to: one-paragraph description, feature list, supported environment, release and
source installation, quick start, documentation links, privacy, status and
limitations, and license. Detailed configuration moves to the guide's
`configuration.md`; both READMEs carry the same facts and links.

### Publication

`.github/workflows/docs.yml` runs on changes to `docs/book/**`, the two README
files, the docs scripts, and itself, plus `workflow_dispatch`.

- `build` uses `peaceiris/actions-mdbook@v2` with `mdbook-version: 0.5.4`, runs
  `scripts/build-docs.sh`, and uploads `docs/book/site` with
  `actions/upload-pages-artifact@v3`.
- `deploy` runs only for a push to `main`, uses the `github-pages` environment
  and `actions/deploy-pages@v4`, and keeps the existing site when the build job
  fails.
- Permissions: workflow-level `contents: read`, `pages: write`,
  `id-token: write`; `concurrency.group: pages` with
  `cancel-in-progress: false`.

The repository setting Pages → Build and deployment → Source must be set to
**GitHub Actions** once. That is the only manual release step; the workflow
itself has no secrets.

## Risks / Trade-offs

- **Translation drift** → structural parity is enforced in CI; behavioral
  changes must touch both editions, and the review checklist includes a parity
  read.
- **mdBook 0.5.4 with `peaceiris/actions-mdbook@v2`** → the action downloads
  release assets by version; verify the first workflow run. If the action
  cannot install the pinned release, fall back to
  `cargo install mdbook --version 0.5.4 --locked` in the same step.
- **Project-path deployment** → `site-url` is `/overglot/<lang>/` and all
  internal links are relative; verify the deployed site, not only `file://`.
- **Large single change** → the work is split by page pairs and by
  infrastructure in `tasks.md`, so a partial implementation still builds.
- **Removed `docs/*.md` paths** → repository references are grepped and updated
  in the same change; external links to raw GitHub files may break, which is
  acceptable for pre-release technical notes.
- **Language switch depends on the `/en/` or `/ru/` segment** → the landing page
  and build layout guarantee it; a custom-domain migration keeps the same paths.

## Migration Plan

1. Add book configuration, landing page, scripts, and workflow; verify a
   two-page skeleton builds and deploys.
2. Write the English guide, then the Russian edition page by page.
3. Update READMEs and repository links.
4. Remove superseded `docs/*.md` files.
5. Enable GitHub Pages → GitHub Actions, push to `main`, and verify language
   switching, deep links, themes, and mobile layout on the deployed URL.

Rollback is a normal revert: the application and its release workflow are
untouched.

## Open Questions

None.
