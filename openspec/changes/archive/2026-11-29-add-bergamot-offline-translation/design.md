# Design

## Context

See `proposal.md` — Why. The constraints that shape this design:

- `crates/overglot-bergamot` already has a working model registry, package plan, verified downloads, repair/removal scaffolding, and a sidecar client with a little-endian `u32` length-prefixed JSON protocol. The registry pins Mozilla's `en→ru` and `ja→en` artifacts; the bundled engine catalog is empty and the native entry point is unimplemented.
- The deployment must not build or ship a C++ shared library. It needs a ready-made engine binary, downloaded on demand and verified.
- `translateLocally` (`XapaJIaMnu/translateLocally`, MIT) is a prebuilt desktop application using the same Bergamot/Marian engine. Its `-p` mode is a headless Firefox-native-messaging server with `Translate`, `ListModels`, and `DownloadModel` commands; it keeps models loaded, resolves `src`/`trg` pairs, and pivots through English when both legs are installed. It reads models from `$XDG_DATA_HOME/translateLocally/<model-dir>/` with a hard-coded `config.intgemm8bitalpha.yml` and a `model_info.json` per directory.
- On the validated target (Fedora 45 KDE, Ryzen 7 5700X3D), the Ubuntu 20.04 x86-64 build runs headless, loads the pinned Mozilla `ja-en` and `en-ru` models, and answers a warm `ja→ru` pivot in 0.44–0.85 s with about 1.6 GB RSS. The upstream `.deb` depends on Qt 6, `libarchive.so.13`, glibc ≥ 2.34, and libstdc++ ≥ 12.
- The upstream binary is from October 2024 and uses the dormant `browsermt/bergamot-translator` lineage. It is a frozen third-party dependency: the app downloads and pins it but does not build or patch it.

## Goals / Non-Goals

**Goals**

- Offer a real offline engine with no build step on the user's machine and no engine binary in the distribution.
- Download, verify, extract, and install the prebuilt engine from Settings, with progress and actionable failures.
- Install the pinned Mozilla model packages in the layout translateLocally expects, with verification, repair, and removal.
- Keep translation local, keep the engine process isolated, and keep the existing engine chain, diagnostics, and cache behavior.
- Reuse the existing length-prefixed JSON framing; only the message schema changes.
- Provide tests for the catalog, `.deb` extraction, model layout, native-messaging client, crash recovery, and the delegated pivot.

**Non-Goals**

- Building C++ in this repository, in CI, or on user machines.
- Bundling `translateLocally` or its Qt runtime in the overglot package.
- Supporting platforms other than Linux x86_64.
- Changing the Mozilla models, training, or quantization.
- Streaming Bergamot output; the engine stays final-text-only.
- Improving pivot quality beyond what translateLocally and the pinned models provide.
- A catalog-update mechanism over the network; both catalogs are bundled and deployment-overridable.

## Decisions

### D1. Keep the pinned model catalog and package plan

The bundled `registry.toml` keeps the `en-ru` and `ja-en` packages pinned to Mozilla Remote Settings, with package ids, file URLs, sizes, SHA-256 digests, model/vocabulary/shortlist wiring, and MPL-2.0 attribution. `package_plan(pair)` stays the single source of truth for the settings panel, readiness, diagnostics, and the cache identity: a direct package, a pivot through English when both legs exist, or unavailable.

The plan deliberately remains app-side even though translateLocally can auto-pivot. The app needs it to show the two package rows, require both legs before calling the engine, and include both package ids in the cache key. Alternative: let translateLocally resolve pairs and show only its model list — rejected because the settings panel and cache identity would lose the explicit plan.

### D2. Generate translateLocally model metadata in the installer

Each package installs into `$XDG_DATA_HOME/overglot/bergamot/translateLocally/<pair>/`. The installer writes three kinds of content:

1. The verified Mozilla files (`model.*.intgemm.alphas.bin`, `vocab.*.spm`, `lex.50.50.*.s2t.bin`).
2. `config.intgemm8bitalpha.yml`, generated from the registry's `model`/`vocab`/`shortlist` wiring. It uses translateLocally's expected top-level `relative-paths`, `models`, `vocabs`, optional `shortlist` with `false`, `beam-size: 1`, `normalize`, `word-penalty`, batch settings, `workspace: 128`, `max-length-factor: 2.5`, and `gemm-precision: int8shiftAlphaAll`.
3. `model_info.json` with `shortName` equal to the pair (`ja-en`), a human-readable `modelName`, `src`/`trg` display names, `srcTags`/`trgTag` BCP-47 tags for pair resolution, `repository`, `version`, and `API`.

The manifest version is bumped so an old install is repairable rather than usable. Verification checks the Mozilla files and both generated files. Alternatives: use translateLocally's `DownloadModel` command with a custom repository — rejected because overglot already has a verified installer and cache/diagnostic integration; use the old `config.yml` — rejected because translateLocally hard-codes `config.intgemm8bitalpha.yml` and its key layout.

### D3. Engine binary is a pinned, downloaded `.deb`, never bundled

A new `data/engine.toml` records the current-platform artifact:

- upstream `.deb` URL, byte size, and SHA-256;
- the archive member path (`usr/bin/translateLocally`), the extracted binary's size and SHA-256;
- attribution fields (project, license, version).

`install_engine` downloads the `.deb` to a temporary file, verifies it, extracts `data.tar.gz` from the `ar` archive, finds the pinned member, verifies the binary's size and SHA-256, and atomically installs it as `$XDG_DATA_HOME/overglot/bergamot/bin/translateLocally` with mode `0755`. A matching installed binary is reused. `OVERGLOT_BERGAMOT_ENGINE` takes precedence for a user-supplied binary, and `OVERGLOT_BERGAMOT_ENGINE_REGISTRY` replaces the catalog.

Alternatives: host the raw binary in overglot releases — deferred because it adds a mirror to operate and the user explicitly wants a download button, not a bundled file; invoke `dpkg-deb`/`ar` at runtime — rejected because those tools are not guaranteed; use the upstream `.deb` — chosen because it is the official artifact and works through the pinned hashes.

### D4. Sidecar is the downloaded `translateLocally -p`

`BergamotSidecar` spawns the resolved binary with `-p`, isolated `XDG_DATA_HOME` (the Bergamot root) and `XDG_CONFIG_HOME` (the Bergamot `config` directory), stdin/stdout pipes, and stderr discarded. It writes a small `translateLocally.conf` in the isolated config root (`cpu_cores=4`, `workspace=128`, `cache_translations=false`) so the engine does not compete with OCR with all hardware threads and does not maintain a second cache. It keeps one process, serializes requests, and restarts once after a crash.

The existing framing (`u32` little-endian length + JSON) is reused. The message schema becomes:

```json
{"id":1,"command":"Translate","data":{"src":"ja","trg":"ru","text":"…"}}
{"id":1,"success":true,"data":{"target":{"text":"…"}}}
{"id":1,"success":false,"error":"…"}
```

`update` messages are ignored until the final success/error. There is no handshake: the first `Translate` doubles as the readiness check, and a spawn/read failure is the actionable engine error. Alternative: keep the custom `overglot-bergamot` sidecar as a protocol translator — rejected because it adds a process and a protocol without removing the third-party dependency; use translateLocally's `ListModels` as a mandatory handshake — deferred because it adds a round trip and the first translate is sufficient.

### D5. Delegate pivot to translateLocally, keep the app-side plan

`BergamotTranslator::translate` computes the plan, requires every planned package to be ready, and sends one `Translate` request with the requested `src`/`trg`. For `ja→ru`, translateLocally runs `ja→en` and `en→ru` internally. The translator does not split the line, does not send intermediate text back through the app, and does not expose pivot legs as separate engine attempts.

The cache identity stays `bergamot:<source>-<target>:<package-ids>`; diagnostics still record one Bergamot attempt per line. Alternative: keep the two Rust-side calls — rejected because it duplicates translateLocally's pivot, doubles the protocol round trips, and is unnecessary.

### D6. Settings downloads the engine; the distribution does not contain it

The Bergamot panel keeps the package plan and per-package actions, and adds an engine section:

- `Installed { path }` when the resolved binary is present;
- `Missing` with **Скачать движок** when the catalog has an artifact for the platform;
- `Manual` when no artifact is catalogued;
- `Downloading` with a progress bar;
- `Error` with the actionable reason.

The download runs on a worker thread and reports progress; a successful install refreshes the runtime on the next `SettingsChanged`. The engine is not shipped in packaging; the catalog URL and hashes are the only distribution content. If the `latest` upstream tag moves, the pinned hash fails closed and the release updates the catalog.

### D7. Tests avoid the network and the real binary where possible

- Catalog parsing/validation, `.deb` ar/gzip/tar extraction, size/SHA mismatch, missing platform, and installed-binary reuse: unit tests with in-memory fixtures and injected downloaders.
- Model layout: unit tests assert the generated `config.intgemm8bitalpha.yml` and `model_info.json`, the `translateLocally/<pair>` path, manifest contents, repair, and removal.
- Protocol and sidecar: a fake native-messaging binary serves deterministic replies, errors, and a crash after N requests; tests cover framing, error mapping, and one restart.
- Translator: fake-engine tests cover direct preference, delegated pivot (one `ja→ru` request), missing legs, unavailable pairs, and `supports`.
- Real engine: an ignored test runs only when `OVERGLOT_BERGAMOT_ENGINE`, `OVERGLOT_BERGAMOT_TEST_ROOT`, and the installed packages are present; it is not part of the default CI gate.

## Risks / Trade-offs

- **Third-party binary is frozen (October 2024) and no build is allowed.** The app cannot pick up newer engine fixes. Mitigation: pin and verify the artifact, keep the engine isolated, and document the trade-off; a future release can update the catalog to a newer upstream build.
- **Distribution compatibility.** The binary is built for Ubuntu 20.04/22.04 and dynamically links Qt 6 and `libarchive.so.13`. It was validated on Fedora 45 KDE; other distributions must be tested. Bundling Qt would make the download larger and add LGPL obligations; it is deferred.
- **CPU feature split.** The upstream release publishes an AVX build and an x86-64 build; the catalog uses the x86-64 build for broad compatibility. The AVX build is faster but requires AVX; a future catalog can select by CPU feature.
- **Memory.** The pivot keeps both models and measured ~1.6 GB RSS on the 16-thread reference. The isolated config limits threads and workspace, but memory remains higher than the model files' ~103 MB; documentation states the expectation.
- **Pivot quality.** The engine inherits Bergamot's `ja→en→en→ru` limitations, including names and honorifics. It is a fallback/low-end tier, not a replacement for a local LLM; the chain still allows a better primary engine.
- **Upstream URL mutability.** The pinned `latest` release URL could change. The catalog records the exact hashes; a mismatch fails closed. The release can mirror the `.deb` or pin an asset id.
- **Licensing.** `translateLocally` is MIT, the Bergamot/Marian components are MPL-2.0/MIT, Qt is dynamically linked under LGPL, and the Mozilla models are MPL-2.0. Notices must cover the downloaded binary and models.
- **Crash isolation.** A native crash takes down the sidecar, not the UI; the client restarts it once per request. The first request after a restart pays the model load.

## Migration Plan

1. Ship the new engine catalog and model layout. Existing installs have no usable Bergamot package under the new layout; the panel shows missing packages and the download action. No configuration migration is needed.
2. Existing `liboverglot_bergamot.so` files and the old sidecar binary are ignored; the new resolver uses `bin/translateLocally` or `OVERGLOT_BERGAMOT_ENGINE`.
3. On the first engine download, the `.deb` is verified, the binary is extracted, and the isolated config is written. No reboot or application restart is required; a new translation spawns the new engine.
4. Rollback: remove `bin/translateLocally` (or unset the override); the engine reports the actionable download error and the chain falls through. Model packages are ordinary files and can be removed independently.

## Open Questions

- Where to host a mirror of the `.deb` (project release or an alternative) and whether to ship an AVX entry selected by CPU features — release packaging decides; the catalog indirection already supports both.
- Whether a later translateLocally release or a different prebuilt Bergamot sidecar should replace the pinned October 2024 binary — deferred until a newer artifact is validated.
- Whether to expose the engine's thread/workspace settings in the settings UI — deferred; the isolated config currently fixes conservative values.
