# Proposal

## Why

The translation-engine change shipped Bergamot as a scaffold: the model registry is empty and the engine cannot translate. The planned native backend would require the project to build and ship its own C++ shared library from `browsermt/bergamot-translator`, including CMake, OpenBLAS/FBGEMM, a C ABI shim, `libloading`, and a release-only build pipeline. That is a large maintenance burden for a pivot-quality engine, and it is not acceptable for this deployment: the engine must be a ready-made binary, downloaded on demand, never built or bundled by overglot.

`translateLocally` is a prebuilt MIT-licensed desktop application built on the same Bergamot/Marian engine. Its `-p` mode is a headless Firefox-native-messaging server: a long-running sidecar that keeps models loaded, accepts `Translate` requests over length-prefixed JSON, and pivots through English automatically when both legs are installed. The same Mozilla model artifacts already pinned by the catalog can be installed in translateLocally's model layout.

## What Changes

- **Prebuilt engine, downloaded by button.** Add a pinned engine catalog (`crates/overglot-bergamot/data/engine.toml`) that records the upstream `translateLocally` Ubuntu `.deb` URL, byte size, SHA-256, the member path of the binary, and the binary's own size/SHA-256. Settings → Translation → Bergamot offers **Скачать движок**; the installer downloads the `.deb`, verifies it, extracts `usr/bin/translateLocally`, verifies the binary, and installs it at `$XDG_DATA_HOME/overglot/bergamot/bin/translateLocally`. The binary is never part of the overglot distribution and nothing is compiled. `OVERGLOT_BERGAMOT_ENGINE` overrides the path, and `OVERGLOT_BERGAMOT_ENGINE_REGISTRY` overrides the catalog.
- **translateLocally model layout.** The model installer keeps the pinned Mozilla `ja-en` and `en-ru` packages and writes translateLocally's expected layout: each package installs into `$XDG_DATA_HOME/overglot/bergamot/translateLocally/<pair>/` with the model, vocabulary, shortlist, a generated `config.intgemm8bitalpha.yml`, and a generated `model_info.json`. The manifest records every installed file, so verification, repair, and removal keep working.
- **Sidecar is `translateLocally -p`.** The app spawns the downloaded binary with `-p` and isolated `XDG_DATA_HOME`/`XDG_CONFIG_HOME`, and speaks Firefox native messaging: a little-endian `u32` length followed by JSON. Requests are `{"command":"Translate","data":{"src","trg","text"}}`; replies carry `success`/`error` and `data.target.text`. No custom sidecar binary, native library, ABI, or build script remains.
- **Pivot is delegated.** For `ja→ru` the app still requires the `ja-en` and `en-ru` packages and keeps the cache identity `bergamot:<source>-<target>:<package-ids>`, but it sends one `ja→ru` request and translateLocally performs the two model passes internally. Direct packages still win over a pivot plan.
- **Settings and docs.** The Bergamot panel shows the engine binary's state (downloadable, downloading, installed, or no catalogued artifact for the platform), the model package plan, and the resolved paths. Documentation describes the download requirement, the third-party binary, the runtime dependencies, the measured memory/latency, and the pivot-quality caveat.

## Capabilities

### New Capabilities

None. The behavior belongs to the existing `translation` and `app-settings` capabilities.

### Modified Capabilities

- `translation`: replaces the native C++ backend requirements with a downloaded prebuilt `translateLocally` engine, native-messaging sidecar, translateLocally model layout, and delegated pivot translation.
- `app-settings`: replaces the native-library installation requirement with an engine-binary download action; the model package plan and per-package management stay.

## Impact

- `crates/overglot-bergamot`: remove the native library loader, the custom sidecar binary, and `libloading`; add the engine catalog and `.deb` extractor, rewrite the protocol/sidecar client for translateLocally, and generate translateLocally model metadata.
- `crates/overglot-app`: rename the native-engine settings state to the engine-binary state, wire the download button and progress, and pass the isolated model/config roots to the sidecar.
- Data: `data/engine.toml` (new) replaces `data/native.toml`; the model registry and pinned Mozilla artifacts stay. Existing model installs migrate by reinstall because the install layout and manifest version change.
- Runtime: the downloaded binary needs Qt 6 (Core, Gui, Network, Svg, Widgets), `libarchive.so.13`, glibc ≥ 2.34, and libstdc++ ≥ 12; the validated target is Linux x86_64 with KDE Plasma 6.7+. The reference measurement is ~0.44–0.85 s per warm `ja→ru` line and ~1.6 GB RSS for the pivot, and the output remains pivot-quality.
- Licensing: `translateLocally` is MIT; the bundled engine components are MPL-2.0/MIT; Qt is dynamically linked under LGPL; the Mozilla models are MPL-2.0. Notices must accompany the download and the model packages.
- Out of scope: bundling the engine binary, building C++ in this repository, non-Linux platforms, and improving pivot translation quality.
