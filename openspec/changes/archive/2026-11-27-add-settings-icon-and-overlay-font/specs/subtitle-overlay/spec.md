# Spec Delta

## ADDED Requirements

### Requirement: Configurable overlay font family

The system SHALL persist an optional font family for overlay text. When unset, the overlay SHALL render with the system sans-serif default. When set, the overlay SHALL shape text with that installed family and SHALL apply a change to the visible overlay without restarting. If the family is unavailable or lacks a required glyph, the renderer SHALL fall back to system fonts and SHALL NOT drop the text.

#### Scenario: Default font family

- **WHEN** no overlay font family is configured
- **THEN** the overlay renders with the system sans-serif default

#### Scenario: Select an installed family

- **WHEN** the user selects an installed font family
- **THEN** the visible overlay uses that family immediately and the setting survives a restart

#### Scenario: Every rendered line uses the family

- **WHEN** a font family is configured
- **THEN** current, previous, and pending text in every populated slot use that family

#### Scenario: Missing glyph fallback

- **WHEN** the selected family does not contain a glyph required by the subtitle text
- **THEN** the renderer substitutes a system font for that glyph and still displays the full text

#### Scenario: Missing family fallback

- **WHEN** the configured family is not installed on the current system
- **THEN** the overlay still renders readable text with system fallback fonts instead of failing or showing blank slots
