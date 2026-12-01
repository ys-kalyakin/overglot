# Tasks

## 1. Expand current in-place cards

- [x] 1.1 Make the card fit report whether the full text fits: extend the
  `fit_card_text` result in `crates/overglot-overlay/src/layout.rs` with a
  completeness flag and add a unit test that a fitting translation is complete
  while a translation truncated inside a tiny source rectangle is not
- [x] 1.2 Add the card layout pass that grows an overflowing card inside the
  surface: width first around the source center, then height, then smaller font
  sizes down to the existing floor, and verify with unit tests that a long text
  grows in both directions and stays inside the region
- [x] 1.3 Draw the opaque background and translation at the grown rectangle in
  `draw_in_place_block`, keep the fading previous phrase on the compact fit, and
  verify with a render test that a long translation covers the taller card and
  the previous card is not grown
- [x] 1.4 Add edge-case tests: a grown card near the region edge is shifted or
  clamped fully inside, and a translation that cannot fit even at the maximum
  card size falls back to ellipsis without leaving the surface
- [x] 1.5 Update `docs/book/en/src/overlay.md` and `docs/book/ru/src/overlay.md`
  to describe growth before ellipsis and the OCR-region limit; verify with
  `scripts/check-docs-parity.sh` and `scripts/build-docs.sh`

## 2. Verification

- [x] 2.1 Run `cargo fmt --check`, `cargo check --workspace`, and
  `cargo test --workspace`; confirm the workspace builds and all tests pass
- [x] 2.2 Confirm the in-place card tests cover growth, clamping, and the
  ellipsis fallback, and that the English and Russian overlay pages describe the
  same behavior
