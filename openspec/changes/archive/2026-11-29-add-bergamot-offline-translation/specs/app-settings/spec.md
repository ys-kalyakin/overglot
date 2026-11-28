# Spec Delta

## ADDED Requirements

### Requirement: Bergamot package plan in settings

The Translation page's Bergamot panel SHALL show the package plan for the selected language pair: a single direct package, or the pair of packages used for pivot translation. Download, repair, and remove SHALL apply to every package the plan needs, and the pair's availability SHALL reflect all required packages.

#### Scenario: Download a pivot pair
- **WHEN** the selected pair needs pivot translation and neither package is installed
- **THEN** the download action installs both packages, showing progress, and the pair becomes available when both are ready

#### Scenario: Missing leg is visible
- **WHEN** one pivot package is ready and the other is missing or corrupt
- **THEN** the panel marks the pair unavailable and names the package that still needs installation or repair

#### Scenario: Remove disables the pair
- **WHEN** the user removes a package the plan needs
- **THEN** the pair becomes unavailable without restarting and the panel explains what is missing

#### Scenario: Pair outside the catalog
- **WHEN** no package or pivot plan exists for the selected pair
- **THEN** the download action is unavailable and the panel explains that the pair is not published

### Requirement: Bergamot engine download in settings

The Bergamot panel SHALL show whether the prebuilt `translateLocally` engine is available and SHALL offer **Скачать движок** when the catalog has an artifact for the platform. The engine binary SHALL NOT be part of the distribution. When no artifact is catalogued or the download fails, the panel SHALL explain the manual route through `OVERGLOT_BERGAMOT_ENGINE`.

#### Scenario: Download the engine from settings
- **WHEN** the engine is missing and a release artifact is catalogued
- **THEN** the panel offers the download, shows progress, verifies the archive and extracted binary, and reports success after the install

#### Scenario: Checksum mismatch
- **WHEN** the downloaded archive or extracted binary does not match the catalog
- **THEN** the panel reports an actionable error, installs nothing, and keeps the download action available for a retry

#### Scenario: Manual installation is explained
- **WHEN** the engine is missing and no artifact is catalogued
- **THEN** the panel explains where to place the binary or which environment variable to set, and does not offer a dead download action

#### Scenario: Engine already installed
- **WHEN** the engine is available at a resolved location
- **THEN** the panel reports it as installed, shows the path, and does not offer the download

#### Scenario: No bundled engine
- **WHEN** the application is installed from its distribution package
- **THEN** the engine binary is absent and the panel requires the download or a user-supplied path before Bergamot can translate
