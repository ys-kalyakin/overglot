# release-distribution Specification

## Purpose

Defines the prebuilt artifacts a public release offers, how users verify and run
them, and how the installable archive differs from the portable executable.

## Requirements

### Requirement: Published release assets

For every version tag the project SHALL attach two Linux x86_64 assets to the
GitHub release: the installable `overglot-<version>-x86_64-unknown-linux-gnu.tar.gz`
archive and the standalone executable
`overglot-<version>-x86_64-unknown-linux-gnu`. Both SHALL be built from the
tagged commit.

#### Scenario: Tagged release

- **WHEN** a `v<version>` tag matching the workspace version is pushed
- **THEN** the release contains the archive and the standalone executable, both
  named with that version and target

#### Scenario: Tag and version mismatch

- **WHEN** the pushed tag does not match the workspace version
- **THEN** the workflow fails before publishing any release assets

#### Scenario: Standalone first run

- **WHEN** a user downloads the standalone executable, makes it executable, and
  runs `./overglot --version` without extracting an archive or running an
  installer
- **THEN** it prints the version of the tagged release

### Requirement: Integrity verification

Every downloadable release asset SHALL be listed in a `SHA256SUMS` file attached
to the same release, with one SHA-256 digest per asset.

#### Scenario: Verify a downloaded release

- **WHEN** the user downloads both assets and `SHA256SUMS` and runs
  `sha256sum --check --ignore-missing SHA256SUMS`
- **THEN** each downloaded asset is checked against its published digest

#### Scenario: Corrupted download

- **WHEN** a downloaded asset does not match its digest
- **THEN** verification reports that asset as failed

### Requirement: Portable executable limits

The standalone executable SHALL start without copying files into a user prefix
or requiring an installer. It SHALL depend on the same host runtime packages as
the archive and SHALL NOT provide a desktop entry, application-menu entry, or
installed icon.

#### Scenario: Portable run

- **WHEN** the user starts the standalone executable from any directory
- **THEN** no binary, desktop entry, or icon is installed into the user prefix

#### Scenario: Desktop integration is unavailable

- **WHEN** the user wants a menu entry and an icon associated with Overglot
- **THEN** the documented answer is the archive, not the standalone executable

### Requirement: Documented installation paths

The English and Russian README files and installation guides SHALL describe both
the archive and the standalone executable, including checksum verification, the
archive's desktop integration, the standalone executable's missing menu entry,
and the same runtime package requirements.

#### Scenario: Both languages agree

- **WHEN** a reader compares the English and Russian installation instructions
- **THEN** both editions offer the same two download paths with equivalent
  requirements and limits

#### Scenario: Reader chooses the portable path

- **WHEN** a reader follows the standalone instructions
- **THEN** the guide shows the download, `chmod +x`, checksum verification, and
  first run without an install step
