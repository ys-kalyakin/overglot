# Tasks

## 1. Pin the empty-preview behavior

- [x] 1.1 Add a unit test in `crates/overglot-app/src/settings_ui/preview.rs` for `history_slots = 0`, `show_pending = true`, and `placeholder = none`; verify it fails while the preview returns only a pending entry, then update it to require a visible current sample. Verify with `cargo test -p overglot-app settings_ui::preview`.
- [x] 1.2 Add a companion test that `history_slots = 0` with `placeholder = source` still returns the pending sample, so the fallback does not remove the existing pending preview. Verify with the same test command.
- [x] 1.3 Add a render-level test for the fallback style that counts pixels matching `style.text_color` and requires at least one, so a background-only texture cannot pass. Verify with the same test command.

## 2. Implement the preview fallback

- [x] 2.1 In `build_preview_content`, detect content with no visible text after slot trimming (placeholder entries are invisible only for `PlaceholderMode::None`, empty non-placeholder entries are invisible) and substitute a single current `SAMPLE_CURRENT` entry. Verify tasks 1.1-1.3 pass.
- [x] 2.2 Run `cargo fmt --all` and confirm the diff is formatted; then run `cargo check --workspace` and `cargo test -p overglot-app settings_ui::preview` and confirm both succeed.

## 3. Document the fallback

- [x] 3.1 Add a short explanation to `docs/book/en/src/settings.md` and the matching paragraph to `docs/book/ru/src/settings.md`: when the pending placeholder is `none` and no other entry is visible, the preview shows a sample translation while the live panel remains blank until the translation arrives. Verify the added text in both files.
- [x] 3.2 Run `scripts/check-docs-parity.sh` and `scripts/build-docs.sh` and confirm both succeed.

## 4. Integration verification

- [x] 4.1 Run `cargo test --workspace` and confirm all tests pass.
- [x] 4.2 Launch the settings window against a temporary copy of a configuration with `history_slots = 0` and `placeholder = "none"`, enable the preview Pending control, and confirm the preview shows readable text and responds to a font-size or text-color change. Record the config path and observation in the change notes.
  - Verified with `/tmp/opencode/overglot-preview/config.toml` (debug) and `~/.config/overglot/config.toml` (release, profile `gta-lcs`): the preview shows the current sample and responds to text size and text color changes; the user confirmed it works.

## Workflow follow-up

- Archive the change after implementation and review are complete.
