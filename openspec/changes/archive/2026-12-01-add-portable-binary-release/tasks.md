# Tasks

## 1. Release pipeline

- [x] 1.1 In `.github/workflows/release.yml`, strip the staged binary and copy it
  to `dist/overglot-${VERSION}-x86_64-unknown-linux-gnu`; verify with a local
  release build that the copied asset is executable and
  `./dist/overglot-${VERSION}-x86_64-unknown-linux-gnu --version` prints that
  version
- [x] 1.2 Add the standalone asset to `SHA256SUMS` and to both the
  `upload-artifact` paths and the `gh release upload` arguments; verify locally
  that `sha256sum --check --ignore-missing SHA256SUMS` passes for the archive
  and the executable
- [x] 1.3 Keep the tag/version gate ahead of packaging and run the `--version`
  smoke test before the upload steps; verify a mismatched tag still exits before
  any `dist/` asset is published and a matching one reaches the upload commands

## 2. Documentation

- [x] 2.1 Update `README.md` and `README.ru.md` under "Install from a release"
  with the standalone download, `chmod +x`, checksum verification, first run,
  and the missing desktop integration; verify both editions give the same
  commands and limits
- [x] 2.2 Update `docs/book/en/src/installation.md` and
  `docs/book/ru/src/installation.md` the same way, including the glibc 2.39+
  baseline and the archive as the menu-integration path; verify both pages
  describe the same runtime packages
- [x] 2.3 Update `packaging/README.md` to name the two release assets and state
  which one installs the desktop entry; verify it matches the workflow's actual
  file names
- [x] 2.4 Run `scripts/check-docs-parity.sh` and `scripts/build-docs.sh`; verify
  both succeed

## Workflow follow-up

- Archive the change after the release workflow succeeds on a tag.
- After the first tagged release, verify the published release contains both
  assets and a `SHA256SUMS` covering them.
