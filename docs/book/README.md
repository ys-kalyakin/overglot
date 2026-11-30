# Documentation site

The user guide is two mdBook sources: `en/src` and `ru/src`. Both books list the
same pages in the same order. GitHub Actions builds them and deploys the result
to <https://ys-kalyakin.github.io/overglot/>.

## Local build

Run from the repository root. The pinned version is mdBook 0.5.4.

```sh
cargo install mdbook --version 0.5.4 --locked
scripts/check-docs-parity.sh
scripts/build-docs.sh
```

`build-docs.sh` checks page parity, builds both books, and assembles the site in
`docs/book/site/` (ignored by Git). If mdBook is already installed, skip the
install command.

## Preview

```sh
python3 -m http.server 8000 --directory docs/book/site
```

Open <http://localhost:8000/>. The root page redirects to the remembered or
browser language; the language link in the menu bar switches the current page.
To preview one book without the assembled site, run `mdbook serve docs/book/en`
or `mdbook serve docs/book/ru`.

## Editing rules

- Change both languages in the same commit. Keep headings, links, commands, and
  config keys equivalent.
- Add or remove a page in both `SUMMARY.md` files at the same position, then run
  the parity check.
- `docs/book/en/lang-switch.js` and `docs/book/ru/lang-switch.js` must stay
  byte-identical.
- Published pages cover user-visible behavior only. Internal notes and spike
  reports stay outside `docs/book`.

## GitHub Pages

The workflow `.github/workflows/docs.yml` builds on documentation changes and
pull requests, and deploys only from `main`. One repository setting is required
once:

1. Open **Settings → Pages**.
2. Under **Build and deployment**, set **Source** to **GitHub Actions**.

No secrets are needed. The site is served from the `/overglot/` project path, so
the books use `site-url = "/overglot/en/"` and `/overglot/ru/`.
