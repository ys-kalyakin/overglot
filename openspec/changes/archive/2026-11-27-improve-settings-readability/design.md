# Design

## Context

The settings window is a standalone `eframe`/`egui` app. `theme::configure` sets one global dark style, and all pages share it. Two `ScrollArea` sites exist: the page content scroll area in `settings_ui/mod.rs` and the Overlay preview inspector in `settings_ui/overlay.rs`. Numeric readouts are right-aligned through `Layout::right_to_left` in `theme::slider_row` and `theme::value_row`, so they end exactly at the content's right edge.

The current style uses 13.5 px body text, 11.5 px helper text, and 12 px monospace, with an 8 px `floating` scrollbar. Because floating scrollbars do not reserve space, right-aligned values are painted underneath the bar. The Overlay inspector additionally forces `ui.set_width(inspector_width)` inside its scroll area, which assumes the scrollbar takes no width.

See proposal.md - Why for the user-facing motivation, and the `app-settings` delta spec for the required behavior.

## Goals / Non-Goals

**Goals:**

- Make the settings window comfortably readable at the default scale, without requiring OS-level scaling.
- Reserve scrollbar space globally so no content can be painted under a vertical scrollbar.
- Keep the existing page structure, navigation, Overlay preview behavior, and responsive Overlay breakpoint.
- Make the sizing decisions centralized and testable.

**Non-Goals:**

- Changing the configuration schema, persistence, validation, or runtime pipeline behavior.
- Restyling the overlay preview panel itself, other than enlarging its annotation labels.
- Introducing a user-adjustable UI scale setting.
- Reworking the settings pages or adding new controls.

## Decisions

### Scale the shared theme instead of the egui zoom factor

Apply the size increase through `theme::configure` and small theme constants. Using `Context::set_zoom_factor` would scale everything but reduce the available logical viewport, which can silently force the Overlay page from its wide two-column layout into the narrow layout at the default window size and compounds with the OS scale factor. Direct style metrics keep the existing layout breakpoints and let individual elements (card padding, sidebar width, scrollbar) grow by different amounts.

Alternatives considered:
- **Zoom factor 1.15–1.2**: rejected because of the effective-viewport change and unpredictable interaction with OS scaling.
- **Per-widget size overrides on each page**: rejected because it duplicates values, drifts between pages, and would not fix the scrollbar globally.

### Typography and density values

Use these theme values (current values in parentheses):

| Token | New value |
|---|---|
| `Heading` | 26 (22) |
| `Body` / `Button` | 15.5 / 15 (13.5) |
| `Small` (helper text) | 13 (11.5) |
| `Monospace` (numeric readouts) | 14 (12) |
| Page title / subtitle | 26 / 14 (22 / 12) |
| `item_spacing` | 10 × 10 (8 × 8) |
| `button_padding` | 14 × 9 (12 × 7) |
| `interact_size` | 36 × 32 (32 × 28) |
| `slider_width` | 220 (180) |
| `combo_width` / `text_edit_width` | 160 / 280 (140 / 260) |
| Card inner margin | 18 (16) |
| `SIDEBAR_WIDTH` / `PAGE_PADDING` | 188 / 28 (176 / 24) |
| Navigation button height | 38 (34) |

The interactive-height floor in the spec is 32 px; the theme targets 32 px of interaction height (36 px wide minimum) to leave room for the larger font. Numeric values keep their monospace treatment at 14 px, which makes digits align and stand out from labels. The in-progress working tree already has most of these metrics at or near the target; the implementation tasks verify them and close the remaining gaps (monospace 13.5 → 14, page title/subtitle, navigation height, preview annotations).

### Use a non-floating scrollbar with reserved space

Set `style.spacing.scroll.floating = false` and use a 12 px bar with `bar_inner_margin = 6.0` and `bar_outer_margin = 4.0`. `ScrollStyle::allocated_width` then reserves `6 + 12 + 4 = 22` px for the vertical bar, and egui places the bar outside the content rectangle. This guarantees the 4 px minimum gap from the spec and removes the overlap for every page without per-call padding. The numeric rows also add a 4 px trailing inset before their right-aligned label so the readout does not sit flush against the content edge when the scrollbar is hidden.

Alternatives considered:
- **Keep floating and set `floating_allocated_width = 20`**: would reduce overlap, but the bar is still conceptually painted over the viewport edge and the style remains fragile if the value is tuned; the spec explicitly asks for reserved layout space.
- **Add right padding inside each `ScrollArea`**: repeated in every scroll site, easy to miss, and does not reserve the space for the scrollbar's hit area.

### Fix the Overlay inspector to use available width

Remove the explicit `ui.set_width(inspector_width)` inside the inspector `ScrollArea`; the inner `Ui` already has the inspector width minus the reserved scrollbar. Letting cards and rows use `available_width()` prevents horizontal clipping and keeps right-aligned readouts inside the content edge in both the wide and narrow Overlay layouts.

### Window sizing

Open at 1280 × 860 logical pixels and allow resizing down to 860 × 620. At 1280 px the content width is `1280 - 188 - 56 = 1036` px, still above the 820 px Overlay wide-layout threshold, so the default experience keeps the preview and inspector side by side. At 860 px the content is 616 px, which uses the existing narrow Overlay layout and preserves the no-horizontal-scrolling requirement. Extract both sizes as constants beside `SIDEBAR_WIDTH` so the window requirement is testable.

### Verification

Extend the `theme.rs` unit tests that construct an `egui::Context`, call `theme::configure`, and assert the minimum text sizes, the non-floating scrollbar, the reserved bar width, and the window-size constants. Keep the existing Overlay breakpoint test; add or adjust cases only if constants change the threshold. Manual verification at the default and minimum window sizes covers label clipping, numeric readout spacing, and the scrollbar gap.

## Risks / Trade-offs

- **Larger default window may not fit small displays** → The minimum size stays 860 × 620 and the window remains resizable; the default is a preference, not a requirement on screen size.
- **Wider controls and larger text can clip long Russian labels** → Increased button padding, wrapped help text, and a manual check of every page at the minimum size; shorten or wrap labels if a control overflows.
- **Reserved scrollbar reduces content width by 22 px** → The default window grows by 160 × 60 px, the Overlay inspector no longer forces a wider content width, and the wide-layout threshold stays unchanged.
- **Non-floating bars are always visually solid when scrolling is needed** → Accepted trade-off for legibility; the bar is wider (12 px) and easier to grab, and it still appears only when needed.
- **Hard-coded font sizes are not user-configurable** → Out of scope; a future UI-scale setting can build on the centralized theme tokens.

## Migration Plan

No migration is required: no persisted settings, APIs, or file formats change. Rollback is a revert of the theme metrics, window dimensions, and Overlay inspector width change.
