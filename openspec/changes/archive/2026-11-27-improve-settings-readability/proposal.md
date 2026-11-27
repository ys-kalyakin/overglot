# Proposal

## Why

The settings window is hard to read and operate: body text is 13.5 px, help text 11.5 px, and numeric readouts 12 px, while the vertical scrollbar is an 8 px floating bar that is painted over the right edge of the content. Right-aligned slider values and configuration values therefore end up directly under the scrollbar, so the numbers are both small and partially obscured.

## What Changes

- Increase the settings typography: body and button text, headings, helper text, and monospace numeric readouts become visibly larger.
- Increase control density metrics: widget interaction height, button padding, item spacing, slider width, card padding, page padding, and sidebar width, and enlarge the default window size accordingly.
- Replace the floating vertical scrollbar with a non-floating scrollbar that reserves layout space, with a clear gap between the content edge and the bar.
- Ensure right-aligned numeric values (slider readouts and value rows) stay fully visible next to the reserved scrollbar on every settings page, including the Overlay inspector and the narrow Overlay layout.
- Keep the existing responsive behavior: the Overlay page still switches to a single column at narrow widths, and all content remains reachable with vertical scrolling only.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `app-settings`: add requirements for readable text/control sizing and for scrollbars that do not overlap content, including numeric readouts.

## Impact

- Settings UI theme and layout: `crates/overglot-app/src/settings_ui/theme.rs`, `mod.rs`, `pages.rs`, `overlay.rs`, and `preview.rs` (preview annotation sizes).
- Default and minimum settings window dimensions in `run_settings`.
- Existing settings UI unit tests for the Overlay wide/narrow breakpoint may need updated dimensions; no configuration schema, persistence, or runtime behavior changes.
