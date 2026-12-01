# Spec Delta

## ADDED Requirements

### Requirement: Readable preview when pending content is hidden

When the preview content would render no visible text because its only entry is a pending placeholder and the pending placeholder mode is `none`, the preview SHALL show a current translation sample instead of an empty panel. The fallback SHALL keep the preview usable for inspecting text, color, size, and layout while pending content is hidden.

#### Scenario: Empty pending preview falls back to a current sample
- **WHEN** the overlay has zero history slots, the preview Pending control is enabled, and the pending placeholder mode is `none`
- **THEN** the preview displays the current translation sample instead of an empty panel

#### Scenario: Fallback reflects text settings
- **WHEN** the fallback sample is visible and the user changes font size, font family, or text color
- **THEN** the preview updates immediately with the new appearance

#### Scenario: Visible pending sample is preserved
- **WHEN** the pending placeholder mode is `source` or `dots`
- **THEN** the preview shows the pending sample as before
