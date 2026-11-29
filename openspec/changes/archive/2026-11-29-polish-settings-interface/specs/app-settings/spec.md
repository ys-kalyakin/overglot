# Spec Delta

## REMOVED Requirements

### Requirement: Non-overlapping vertical scrollbar
**Reason**: The permanently visible reserved scrollbar is visually heavy and is replaced by scrollbar-free content that still scrolls with the wheel, trackpad, and keyboard.
**Migration**: No user action or configuration change is required. Scrolling remains available with the wheel/trackpad and Page Up/Page Down, and no setting is removed.

## ADDED Requirements

### Requirement: Scrollbar-free settings content
The settings window SHALL NOT draw persistent vertical scrollbar tracks in page content or the Overlay inspector and SHALL NOT reserve layout width for them. Every page SHALL remain scrollable with the mouse wheel, trackpad, and Page Up/Page Down keys, and right-aligned values SHALL remain fully visible at every supported window size.

#### Scenario: No visible scrollbar
- **WHEN** a settings page is taller than the viewport
- **THEN** the page scrolls without drawing a scrollbar track or reserving a bar column

#### Scenario: Right-aligned value visible
- **WHEN** a page shows a right-aligned numeric readout and its content overflows
- **THEN** the full value stays inside the content area

#### Scenario: Keyboard scrolling
- **WHEN** the pointer is over the settings window and the user presses Page Down or Page Up
- **THEN** the active page scrolls by one viewport in that direction

### Requirement: Font-safe settings marks
The settings window SHALL render active-state, reorder, separator, and dimension marks with painted shapes or Cyrillic/ASCII text instead of glyphs missing from the bundled UI font. No settings control SHALL show a missing-glyph box.

#### Scenario: Active profile marker
- **WHEN** the Profiles page lists active and inactive profiles
- **THEN** each row shows a painted filled or hollow dot with no text-glyph placeholder

#### Scenario: Engine order actions
- **WHEN** the Translation page shows the engine chain
- **THEN** reorder actions use readable text labels instead of arrow glyphs

#### Scenario: Value separators
- **WHEN** the Overview or Bergamot panel shows a language pair, region size, or package status
- **THEN** separators use Cyrillic or ASCII text that the bundled font renders

### Requirement: Labeled overlay history controls
The Overlay page SHALL label the two numeric history controls as **Предыдущих реплик** and **Строк в реплике** and SHALL explain that they set how many previous lines remain visible and how many wrapped lines each subtitle can occupy.

#### Scenario: History controls are labeled
- **WHEN** the user opens the Overlay page's History card
- **THEN** both numeric groups have visible labels and the ranges 0–4 and 1–4 are clear

#### Scenario: Preview reflects changes
- **WHEN** the user changes either numeric control
- **THEN** the preview updates and the help text describes the effect on panel height

### Requirement: Target language picker
The Translation page SHALL present the target language as a labeled picker with common languages (Russian, English, Japanese, German, French, Spanish, Chinese, Korean, Ukrainian). It SHALL show a saved custom code as the current value and SHALL keep custom code entry reachable. Selecting a language SHALL save it to the active profile and apply it to subsequent translations without clearing the cache.

#### Scenario: Choose a common language
- **WHEN** the user opens the target-language picker and selects English
- **THEN** the profile saves `en`, the picker shows English, and later translations use English

#### Scenario: Existing custom code
- **WHEN** the active profile already stores a code outside the common list
- **THEN** the picker shows that code as the current value instead of falling back to Russian or an empty value

#### Scenario: Custom code
- **WHEN** the user chooses "Другой код…" and enters a non-empty code
- **THEN** the custom code is saved and used for subsequent translations

#### Scenario: Empty custom code
- **WHEN** the user clears the custom code
- **THEN** validation reports the empty target language next to the control and the previously saved value remains in effect
