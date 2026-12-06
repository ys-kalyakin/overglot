# Proposal

## Why

PP-OCRv6 sometimes misses one subtitle line while recognizing the line below it:
white pixel text over a bright, patterned background can fall below the detector's
default box threshold. In a live Ace Attorney frame, `Y-Yes, Your Honor.` was never
recognized or translated, while `Is there a problem?` on the dark bench was. The
same frame reads both lines at ~0.99 confidence after grayscale contrast
normalization. A global preprocessing change could regress games that currently
work, and no existing OCR setting fixes the case.

## What Changes

- Add a per-profile boolean `ocr.enhance_contrast`, default `false`.
- When enabled for the active profile, convert the OCR input frame to grayscale and
  stretch its contrast (autocontrast) before detection. The original frame remains
  in use for the change gate, background-plate test, and overlay geometry.
- The global `[ocr].enhance_contrast` value is the default for newly created
  profiles; editing the toggle changes only the active profile.
- Show the toggle in the Profiles section with help explaining that it helps light
  text on busy backgrounds but may add false detections.
- Apply the setting live on profile switch without restarting or reloading OCR
  models.
- Document the key in both documentation languages.
- Keep the default and disabled path byte-identical: no preprocessing, no
  behavioral change for other games.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `game-profiles`: profile-owned OCR contrast override and its migration,
  duplication, rename, and switch behavior.
- `subtitle-ocr`: optional contrast-normalized OCR input and its geometry and
  diagnostics guarantees.
- `app-settings`: per-profile OCR contrast control, persistence, and live apply.

## Impact

- `crates/overglot-settings/src/config.rs`: global default and TOML parsing.
- `crates/overglot-settings/src/profile.rs`: profile field, TOML round-trip,
  validation, and merge.
- `crates/overglot-settings/src/controller.rs`: save profile-owned edits without
  changing the global default.
- `crates/overglot-app/src/pipeline/state.rs`: pipeline flag and OCR input
  preprocessing at dispatch.
- `crates/overglot-app/src/runtime/mod.rs`: effective config mapping and tests.
- `crates/overglot-app/src/settings_ui/pages.rs` and
  `crates/overglot-i18n/src/catalog.rs`: Profiles control and bilingual labels.
- `crates/overglot-ocr/src/engine.rs`: reusable contrast-normalization helper.
- `docs/book/en/src/configuration.md`, `docs/book/ru/src/configuration.md`,
  `docs/book/en/src/ocr.md`, `docs/book/ru/src/ocr.md`: setting documentation.
- No new dependencies; capture, translation, and overlay contracts are unchanged.
