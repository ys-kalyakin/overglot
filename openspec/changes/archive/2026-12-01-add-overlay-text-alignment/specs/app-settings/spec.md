# Spec Delta

## ADDED Requirements

### Requirement: Overlay text alignment control

The Overlay page SHALL provide a **Text alignment** control with Left, Center, and Right options in the Text group, visible in both panel and in-place modes. The control SHALL update the live preview immediately, persist through the normal auto-save flow, and apply to the running overlay without a restart. Presets SHALL preserve the selected alignment; the Text group reset and the full Overlay reset SHALL restore Left.

#### Scenario: Control visible in both modes

- **WHEN** the Overlay page is open in panel or in-place mode
- **THEN** the Text group shows the Text alignment control with the current value selected

#### Scenario: Preview updates immediately

- **WHEN** the user selects Left, Center, or Right
- **THEN** the preview redraws panel lines or in-place card text with that alignment before the settings are saved

#### Scenario: Live overlay applies the change

- **WHEN** the user changes the alignment while the pipeline is running
- **THEN** the visible overlay uses the new alignment without a restart

#### Scenario: Selection is saved

- **WHEN** the user changes the alignment and pauses
- **THEN** the configuration file contains the new `overlay.text_align` value through the normal auto-save flow

#### Scenario: Preset preserves alignment

- **WHEN** the user applies an overlay preset while a non-default alignment is selected
- **THEN** the preset appearance values apply and the alignment remains selected

#### Scenario: Text group reset

- **WHEN** the user resets the Text group
- **THEN** the alignment returns to Left along with the text size, color, and font family defaults

#### Scenario: Full overlay reset

- **WHEN** the user resets the whole Overlay section
- **THEN** the alignment returns to Left and the preview shows left-aligned text
