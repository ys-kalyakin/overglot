# Spec Delta

## ADDED Requirements

### Requirement: Bergamot model catalog

The system SHALL ship a pinned catalog of model packages recording each file's URL, size, SHA-256, the package id, and license attribution. Packages SHALL install in the engine's layout, and a pair SHALL be usable only while its package is installed, verified, and catalogued. A deployment SHALL be able to replace the catalog.

#### Scenario: Install a catalogued package
- **WHEN** the user downloads the catalogued package for a language pair
- **THEN** every file is downloaded, verified against the recorded size and SHA-256, installed in `translateLocally/<pair>/`, and the pair becomes usable without restarting

#### Scenario: Checksum mismatch
- **WHEN** a downloaded file's size or SHA-256 does not match the catalog
- **THEN** nothing is installed, the download fails with an actionable error, and the pair stays unavailable

#### Scenario: Pair outside the catalog
- **WHEN** the selected pair is not present in the catalog
- **THEN** the pair is reported unavailable and explains that no package is published for it

#### Scenario: Alternative catalog
- **WHEN** a catalog file is supplied through the documented environment override
- **THEN** its packages are used instead of the shipped catalog

### Requirement: Prebuilt Bergamot engine

The `bergamot` engine SHALL translate through a prebuilt `translateLocally` binary running as a `-p` native-messaging sidecar. The binary SHALL NOT be built by this repository and SHALL NOT be part of the distribution; it SHALL be downloaded on demand. Translation SHALL be local, keep the model loaded, and run outside the UI process.

#### Scenario: Offline translation
- **WHEN** the downloaded engine and the required model package are available
- **THEN** the line is translated locally through `translateLocally -p` and no network request is made

#### Scenario: Engine missing
- **WHEN** the engine binary is not installed but the model package is ready
- **THEN** the engine reports an actionable error naming the download action and the chain may fall through

#### Scenario: Model missing
- **WHEN** the model package is not installed and the engine is available
- **THEN** the error names the missing package and the download action, not the engine

#### Scenario: Engine crash
- **WHEN** the sidecar exits while serving a request
- **THEN** the client restarts it once, retries the request, and reports a normal engine failure only if the retry also fails

### Requirement: Bergamot engine installation

The engine SHALL come from a pinned catalog entry recording the upstream `.deb` URL, size, SHA-256, member path, and extracted binary size/SHA-256. Install SHALL verify both, SHALL NOT require a build step, and SHALL write only under the overglot data directory. A user-supplied binary and an alternative catalog SHALL be honored through their documented overrides.

#### Scenario: Download the engine
- **WHEN** the user activates **Скачать движок** and a catalogued artifact exists for the platform
- **THEN** the `.deb` is downloaded, verified, the pinned binary is extracted and verified, installed at `bin/translateLocally`, and the engine uses it without reinstalling the application

#### Scenario: Archive or binary checksum mismatch
- **WHEN** the downloaded `.deb` or the extracted binary does not match the catalogued size or SHA-256
- **THEN** nothing is installed, the download fails with an actionable error, and the engine stays unavailable until a valid binary is supplied

#### Scenario: Engine already installed
- **WHEN** the installed binary matches the catalogued size and SHA-256
- **THEN** the installer reuses it and does not download again

#### Scenario: User-supplied engine
- **WHEN** `OVERGLOT_BERGAMOT_ENGINE` points at a file
- **THEN** the engine uses that file and does not require a download

#### Scenario: Alternative engine catalog
- **WHEN** an engine catalog is supplied through its documented environment override
- **THEN** its artifact entry is used instead of the bundled one

### Requirement: translateLocally model layout

For every installed package the system SHALL write the engine's expected metadata next to the verified model files: `config.intgemm8bitalpha.yml` generated from the catalog's model/vocabulary/shortlist wiring and `model_info.json` carrying the pair, display names, and BCP-47 tags. The installed manifest SHALL include both generated files, and verification SHALL require them.

#### Scenario: Generated metadata
- **WHEN** a package is installed
- **THEN** the package directory contains the model, vocabulary, shortlist, `config.intgemm8bitalpha.yml`, `model_info.json`, and a manifest whose hashes cover all of them

#### Scenario: Missing metadata
- **WHEN** one of the generated metadata files is deleted
- **THEN** the package is reported partial or corrupt and repair rewrites the missing file

### Requirement: Bergamot pivot translation

When the requested source→target pair has no direct package but both the source→English and English→target packages are installed and verified, the `bergamot` engine SHALL send one request for the requested pair and SHALL let `translateLocally` perform the pivot through English. It SHALL use the direct package when one exists, and it SHALL include every package used in the cache identity so that direct and pivot results never collide.

#### Scenario: Japanese to Russian through English
- **WHEN** `ja→ru` has no direct package while `ja→en` and `en→ru` are ready
- **THEN** the engine sends one `ja→ru` request, translateLocally translates to English and then to Russian locally, and the result is delivered as one translation

#### Scenario: One pivot leg missing
- **WHEN** a pivot pair is configured but one leg's package is not ready
- **THEN** translation fails with an actionable error naming the missing leg and the chain may fall through

#### Scenario: Direct package preferred
- **WHEN** both a direct package and pivot legs are available for a pair
- **THEN** the direct package performs the translation

#### Scenario: Distinct cache identity
- **WHEN** the same source text is translated directly and through a pivot under otherwise equal settings
- **THEN** the two results are cached under different identities and never served for each other

### Requirement: Native-messaging sidecar framing

The sidecar client SHALL speak Firefox native messaging: a little-endian `u32` length followed by JSON. `Translate` requests SHALL carry `src`, `trg`, and `text`; replies SHALL carry the translated text or an error. `update` frames SHALL be ignored until the final reply.

#### Scenario: Translate round trip
- **WHEN** the client writes a valid `Translate` frame and the sidecar replies
- **THEN** the client delivers the translated text and keeps the process alive for the next request

#### Scenario: Engine error reply
- **WHEN** the sidecar replies with `success: false`
- **THEN** the engine returns the reply's error text as a normal engine failure and the chain may fall through

#### Scenario: Corrupt frame
- **WHEN** the length prefix or JSON payload is corrupt
- **THEN** the client reports a protocol error instead of hanging or over-allocating
