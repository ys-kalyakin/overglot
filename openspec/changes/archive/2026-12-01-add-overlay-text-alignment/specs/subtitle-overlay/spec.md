# Spec Delta

## ADDED Requirements

### Requirement: Configurable overlay text alignment

The system SHALL persist one text alignment for overlay text and apply it to panel lines and in-place cards. Values SHALL be `left`, `center`, and `right`; the default SHALL be `left`. A change SHALL apply to the visible overlay without restart. An unknown stored value SHALL fall back to `left` with a warning.

#### Scenario: Default alignment

- **WHEN** the configuration has no `overlay.text_align` key
- **THEN** panel lines and in-place cards render left-aligned

#### Scenario: Panel lines follow the alignment

- **WHEN** the overlay is in panel mode and the alignment is `center` or `right`
- **THEN** every rendered line in current, previous, and pending slots uses that alignment
- **AND** wrapping, line caps, and panel width are unchanged

#### Scenario: In-place cards follow the alignment

- **WHEN** the overlay is in place and the alignment is `center` or `right`
- **THEN** the current card and the previous-phrase card use that alignment
- **AND** text that does not fit is still wrapped, shrunk, or ellipsized inside the card

#### Scenario: Live alignment change

- **WHEN** the user changes the alignment while the overlay is visible
- **THEN** the panel or in-place cards redraw with the new alignment without a restart

#### Scenario: Alignment survives restart

- **WHEN** the user selects an alignment and restarts the application
- **THEN** the overlay restores that alignment from the saved configuration

#### Scenario: Unknown stored alignment

- **WHEN** the configuration contains a value other than `left`, `center`, or `right`
- **THEN** the overlay renders left-aligned and reports a configuration warning
