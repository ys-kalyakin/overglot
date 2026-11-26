# Design

## Context

See `proposal.md` for motivation and `specs/app-settings/spec.md` for the behavior
contract. The current implementation is a single `SettingsApp` in
`crates/overglot-app/src/settings_ui.rs` (about 1,100 lines) that renders every section
into one vertical `ScrollArea`: setup checklist, region, languages, credential, models,
and a collapsed `Capture, overlay, and pipeline` block with raw sliders.

Relevant current pieces:

- `SettingsController` validates and persists the whole `Config` atomically.
- `SettingsDraft` keeps a working copy and auto-saves after 500 ms; its current error is a
  single string.
- `OverlayStyle` in `overglot-core` already contains every appearance field.
- `overglot-overlay::layout::TextRenderer::render_panel` and the `placement` module are
  public and implement the real wrapping, truncation, dimming, placeholder, background,
  and placement rules.
- The runtime owns the capture/pipeline threads; the settings window runs on its own
  thread and sends `UiCommand::SettingsChanged` after a save.
- The settings window currently uses stock `egui::Visuals::dark()`.

Constraints:

- No configuration schema, default, or range changes.
- No captured-frame preview; the region-picker specification prohibits one, and the
  overlay preview must work before capture exists.
- Keep `run_settings`, `SettingsHandles`, and `UiCommand` as the public boundary used by
  `main.rs` and `runtime.rs`.
- eframe/egui 0.37; avoid new dependencies.
- The preview must match the live overlay closely enough to tune font, wrapping,
  truncation, dimming, placeholder, and colors.

## Goals / Non-Goals

**Goals:**

- A persistent Studio shell with a left navigation and focused pages.
- A first-class Overlay page with a real live preview, presets, grouping, and reset.
- A save model that matches the existing auto-save: clear state, inline errors, no
  redundant Apply/Revert footer.
- A maintainable settings module that can grow without turning into another monolith.
- All existing user-editable settings remain reachable, including OCR tuning and provider
  model fields that the current window does not expose.

**Non-Goals:**

- Tray HUD, on-game test panel, system light/dark theme.
- Changes to overlay runtime behavior, placement rules, or rendering output.
- Persisting presets, page selection, or preview toggles in the config.
- Replacing native window decorations or introducing a custom title bar.
- Adding an icon-font or UI-framework dependency.

## Decisions

### D1. Navigable shell with a page enum

Add:

```rust
enum SettingsPage {
    Overview,
    Overlay,
    Translation,
    Capture,
    Advanced,
    Setup,
}
```

`SettingsApp` owns `page: SettingsPage`. The shell is a top toolbar, a 176 px left
navigation panel, and a central page area. `Setup` is present only while
`SetupFacts::remaining()` is non-empty. The initial page is `Setup` when onboarding is
incomplete and `Overview` otherwise. After setup completes, the Overview page shows a
completion chip and the `Setup` entry disappears.

The toolbar contains the runtime status pill, Pause/Resume, and an overflow menu with Quit
and "Open config folder". Runtime errors and configuration warnings appear as a global
banner below the toolbar so they are visible from any page. Page headers show the title,
a one-line description, and the save state.

Window defaults change to 1120x800 with a 760x540 minimum. The sidebar stays visible at
the minimum width; the Overlay page switches from two columns to one when the content
width drops below 820 px. The page body never scrolls horizontally.

Alternatives considered:

- **Top tabs only.** Rejected: six sections with Russian labels do not fit at 760 px, and
  the original problem was losing context in a long scroll.
- **Keep one scroll and add anchors.** Rejected: it preserves the current discoverability
  problem and cannot give the Overlay page a stable preview.
- **Custom decorated window.** Rejected: Wayland move/resize and window controls add risk
  for little gain; native decorations are consistent with KDE.

### D2. Split `settings_ui.rs` into a focused module tree

Replace `src/settings_ui.rs` with `src/settings_ui/`:

```text
settings_ui/
  mod.rs       public API, SettingsApp, eframe::App, shell, polling, page dispatch
  theme.rs     palette, egui visuals, spacing, card/button/segmented/slider helpers
  preview.rs   OverlayPreview, sample content, texture cache, mock scene
  presets.rs   OverlayPreset, preset values, matching, group resets
  overlay.rs   Overlay page composition and control groups
  pages.rs     Overview, Translation, Capture, Advanced, Setup
```

`mod.rs` re-exports `run_settings`, `SettingsHandles`, and `UiCommand`, so `main.rs` and
`runtime.rs` keep their imports. The existing model/picker polling stays in `SettingsApp`.

Alternatives considered:

- **Keep one file.** Rejected: the current file is already 1,100 lines; preview, theme,
  and five pages would roughly double it and make state borrowing hard to review.
- **A separate settings crate.** Rejected: the UI needs app state (`outputs`, picker,
  models, runtime handles) and would create a circular boundary.

### D3. Reuse the real overlay renderer for the preview

The preview calls the existing public `TextRenderer::render_panel` and `placement`
helpers directly; no new overlay API is required. `OverlayPreview` holds one lazily created
`TextRenderer`, the last `OverlayStyle`, the preview state, the selected output width, and
the resulting `TextureHandle`.

A frame is rendered only when the style, preview state, or output width changes:

1. Build sample `PanelContent` from the current style and `PreviewState`:
   - current: a Cyrillic/Latin sample line;
   - optional previous lines, oldest to newest, using a small set of sample lines with
     different lengths so wrapping and truncation are visible;
   - optional pending line;
   - cap the entries to `history_slots + 1`, dropping the oldest.
2. `PanelLayout::new(style, output_width)` gives the maximum height used for placement.
3. `TextRenderer::render_panel(&content, style, output_width)` gives the actual panel
   pixels and compact height.
4. `placement::anchor` and `placement::anchored_rect` place the panel against a mock
   subtitle region in output coordinates.
5. Upload the premultiplied pixels with
   `ColorImage::from_rgba_premultiplied(...)` and `ctx.load_texture`.

The selected output comes from `SettingsApp::outputs`; if none is selected or no output is
connected, use a mock 1920x1080 logical output. The preview caption shows the output name
and the effective scale.

The mock scene is drawn with egui primitives: a subtle gradient, abstract game-like
shapes, a dashed subtitle-region outline, and the panel texture composited on top. It
never contains captured pixels.

Alternatives considered:

- **Approximate the panel with egui text.** Rejected: it would not match cosmic-text
  wrapping, truncation, glyph fallback, or dimming, so the preview could lie.
- **Render a thumbnail of the whole monitor.** Rejected: a 900 px panel on a 1920 px
  output scaled into a 540 px card makes 28 px text roughly 8 px, which is unreadable.
- **Add a preview API to `overglot-overlay`.** Not needed; `layout` and `placement` are
  already public. Keeping the wrapper in the app avoids expanding the overlay crate's
  surface.

### D4. Detail-crop preview instead of a full-monitor thumbnail

The preview is a cropped view around the mock subtitle region and the panel, scaled to fit
the card. This keeps text readable while still showing the panel on the configured side
and with the configured gap. The crop includes a margin around the region and panel, and
the panel texture is drawn at the same relative position it would occupy on the output.

The mock region sits at roughly 58% of the output height, leaving room for a below panel
and an above panel. Placement uses the same anchor/anchored-rect logic as the runtime, so
fallback and no-fit errors are visible in the preview. If placement fails, the card shows
the placement error and no panel; controls remain usable.

The preview header has `Below`/`Above` placement controls and `History`/`Pending` toggles.
The toggles affect only the preview; they are not persisted. The caption reports the
output and scale (for example, "Фрагмент 1920x1080 · 62%").

### D5. Sticky preview, scrollable inspector

At content widths of 820 px or more, the Overlay page uses two columns: the preview on the
left (about 55%) and a scrollable inspector on the right. The preview does not scroll with
the inspector. At narrower widths the page becomes a single vertical scroll with the
preview first and the inspector below.

The inspector groups controls into cards:

- **Position** — placement, gap.
- **Text** — font size with `A-`/`A+`, text color.
- **Panel** — width, padding, corner radius, background color and opacity.
- **History** — previous lines, lines per subtitle, dimming.
- **Pending** — source text, dots, nothing.
- **Behavior** — auto/manual advance mode, minimum visible time (disabled in manual).
- A reset card exposes a reset for each group and for the whole Overlay section.

Grouping is intent-based, not config-structure-based. Controls use human labels and
short help text; technical names never appear as the only label.

### D6. Presets are UI-only and do not touch position

Define `OverlayPreset` with `Default`, `Cinema`, `Compact`, and `High contrast`. Each
preset covers typography, panel, history, and pending placeholder values:

| Field | Default | Cinema | Compact | High contrast |
|---|---|---|---|---|
| `font_size` | 28 | 36 | 20 | 32 |
| `max_width_px` | 900 | 1100 | 720 | 1000 |
| `history_slots` | 2 | 2 | 1 | 2 |
| `slot_lines` | 2 | 3 | 2 | 2 |
| `previous_alpha` | 0.5 | 0.55 | 0.45 | 0.6 |
| `placeholder` | Source | Source | Source | Source |
| `padding` | 12 | 16 | 8 | 14 |
| `corner_radius` | 8 | 12 | 6 | 4 |
| `text_color` | white | white | white | white |
| `background` | `#000000B0` | `#000000C8` | `#000000B4` | `#000000F5` |

Placement and gap are deliberately excluded: changing a preset must not flip the panel to
the other side of the user's subtitles. The preset indicator compares only
preset-controlled fields; changing position or behavior does not clear it, while changing
a preset-controlled value switches the indicator to `Custom`.

Presets and resets modify only `config.overlay.style` (and the Overlay page's dialogue
behavior controls); they never touch capture, translation, OCR, or credential values. No
preset or selection is persisted.

Section reset restores the whole Overlay page: `OverlayStyle::default()` plus
`advance_mode = Auto` and `min_visible_ms = 1000`. Group resets touch only their group.

### D7. Save state and inline validation

The toolbar/page header derives a `SaveState`:

- `Error` when `SettingsDraft` has a validation error;
- `Saving` when the draft is dirty;
- `Saved` otherwise.

The existing debounced auto-save remains. The footer with `Apply now` and `Revert` is
removed. Transient confirmations (region saved, credential cleared) become short inline
status messages; they do not compete with the save state.

To place errors next to the affected field, change `SettingsDraft`'s internal error from a
string to `Option<ConfigError>` and add:

```rust
pub fn last_error(&self) -> Option<&str>;          // message for banners
pub fn last_error_field(&self) -> Option<&'static str>; // ConfigError::InvalidValue field
```

The UI maps field prefixes to pages and controls:

- `overlay.style` → Overlay page;
- `general.target_language` → target language control;
- `translation.deepseek.model` → provider model control;
- `capture.*`, `ocr.*`, `pipeline.*`, `dialogue.*`, `translation.*` → their page/group.

Range-limited controls prevent most invalid values; the inline path mainly covers empty
target language/model, write failures, and future fields. An invalid draft still blocks
closing with an explanatory banner.

### D8. Studio theme and control language

`theme.rs` defines the Studio palette and configures egui once:

- background `#0F131A`, sidebar `#141924`, surfaces `#1B1F2A`, inputs `#121722`;
- borders `#2A3140`, primary text `#F4F6FB`, muted `#A7B0C2`;
- accent `#6EC7FF`, success `#6EE7B7`, warning `#FBBF24`, error `#FB7185`;
- 10 px card radius, 6 px control radius, 1 px borders, no fake shadows;
- body 13.5 px, page title 22 px, captions 11.5 px; accent used for selection and primary
  actions only.

Widget helpers:

- `card` — surface fill, border, rounded corners, 16 px inner margin;
- `primary_button` / `secondary_button` / `ghost_button`;
- `segmented` — a compact group for 2–4 exclusive choices;
- `slider_row` — label, value, full-width slider, optional help tooltip;
- `setting_row` — label/help on the left, control on the right for form-style pages.

Navigation items use text labels and a slim accent bar; the app mark is drawn with egui
shapes. No icon-font dependency is introduced. The active item also gets a subtle surface
fill. The toolbar status pill uses text plus color, so color is never the only signal.
Focus rings use the accent color; all controls remain keyboard reachable.

The theme is applied in `SettingsApp::new`; native window decorations stay enabled.

### D9. Page migration and reachability

Settings move to pages as follows:

| Page | Contents |
|---|---|
| Overview | runtime status, setup summary, capture/overlay state, quick actions, current monitor and region, warnings |
| Overlay | preview, presets, position, text, panel, history, pending, behavior, resets |
| Translation | source language, target language, game notes, context lines, minimum context chars, DeepSeek model, credential |
| Capture | game monitor, region picker, capture FPS, capture permission/reconnect, OCR models |
| Advanced | capture/overlay backend, pipeline timing and minimum text, dialogue max pending, concurrency and timeout, OCR confidence/min chars/threads, diagnostics, config path |
| Setup | five-item checklist with progress and actions; visible only while incomplete |

This exposes OCR tuning and the provider model, which exist in the config but were not
exposed before. The fixed OCR engine is shown read-only in Advanced. Managed values
(`restore_token`, setup flags, config version) are not editable controls.

### D10. Testing strategy

- Pure tests for preset values, preset matching, group resets, and section reset.
- Pure tests for sample preview content: history/pending combinations, entry order,
  capping to `history_slots + 1`, and placeholder behavior.
- Tests for placement of the preview panel with the mock output and region, including the
  no-fit error.
- Tests for `SaveState` derivation and error-field mapping.
- Tests for available navigation pages with complete and incomplete setup.
- Existing config, runtime, overlay, and pipeline tests remain unchanged.
- Manual KDE check: 1120x800 and 760x540, live preview updates, presets, reset, inline
  error, close-with-invalid-draft, setup page, no horizontal scrolling, and the real
  overlay still updates after an auto-save.
- `cargo fmt --check`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`.

No new test dependency is introduced.

## Risks / Trade-offs

- **Preview and live overlay can diverge at fractional scale.** → Use the same renderer
  and the selected output's logical width; document that the compositor's integer scale
  may still differ, and cover it in the manual KDE check.
- **`TextRenderer` initialization and re-rendering can cost time.** → Lazy-initialize on
  the first Overlay page visit, cache the texture, and re-render only when the style,
  preview state, or output width changes.
- **A 2000 px panel still shrinks to small text in the preview crop.** → The crop is
  centered on the panel and scale is reported; the largest widths are an edge case. A
  zoom control can be added later without changing the data model.
- **The preview texture is large while dragging sliders.** → Re-render at most once per
  frame and only on change; the 500 ms save debounce keeps the real overlay from being
  recreated on every tick.
- **Removing Apply/Revert may surprise users who want to discard edits.** → Auto-save is
  already the behavior, the dirty window is short, and per-group/section reset covers the
  useful undo case.
- **Exposing OCR and provider settings adds surface area.** → Keep them in Advanced with
  the same validation ranges and a section reset; no schema or default changes.
- **Custom theme contrast can regress at 150% scale or with system font fallback.** →
  Use a contrast-checked palette, test at 100% and 150%, and keep text labels alongside
  color states.
- **The project has no UI snapshot tests.** → Test pure state/logic and rely on the manual
  KDE visual check; adding `egui_kittest` is intentionally out of scope.

## Migration Plan

No configuration migration. Existing TOML files load unchanged, presets and page state are
not persisted, and the public `run_settings`/`SettingsHandles`/`UiCommand` boundary is
preserved. Rollback is a code revert; no persistent state is rewritten.

## Open Questions

None.
