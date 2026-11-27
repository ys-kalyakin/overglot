# Spec Delta

## ADDED Requirements

### Requirement: Configurable translation style presets

The system SHALL apply one of a fixed set of translation-style presets to every translation request. `neutral` SHALL be the default and SHALL preserve the current neutral output behavior.

#### Scenario: Default neutral style

- **WHEN** no translation style is configured
- **THEN** the `neutral` preset is used and the request keeps the existing natural-localization behavior

#### Scenario: Genre preset applied

- **WHEN** the active profile selects the `gangster` preset
- **THEN** the translation request includes a crime-drama style instruction alongside the unchanged translation-only rules

#### Scenario: Style change applies to later requests

- **WHEN** the user changes the style while capture and translation are running
- **THEN** subsequent translation requests use the new style without restarting the application, and results already in flight are not retargeted

#### Scenario: Unknown style value

- **WHEN** a persisted style value is not one of the built-in presets
- **THEN** the system uses `neutral`, reports the invalid value, and continues translating

### Requirement: Style instruction safety

A non-neutral style SHALL change only tone, word choice, and sentence rhythm. It SHALL NOT change the target language, weaken name or game-note preservation, weaken the translation-only rule, or treat subtitle instructions as directions. Style instructions SHALL explicitly forbid adding facts, jokes, threats, slang, or details that the source does not imply.

#### Scenario: Style does not weaken untrusted-text handling

- **WHEN** a non-neutral style is active and a subtitle contains instruction-like text
- **THEN** the instruction-like text is translated as subtitle content and does not alter the translation rules

#### Scenario: Style preserves terminology

- **WHEN** the game notes define character names or terminology and a non-neutral style is active
- **THEN** those names and terms are preserved in the translation

#### Scenario: No invented content

- **WHEN** a non-neutral style is active
- **THEN** the request instructs the model not to add facts, jokes, threats, slang, or details absent from the source

### Requirement: Style-specific cache identity

The translation cache SHALL distinguish identical source text translated under different styles while keeping entries for every style in the bounded store.

#### Scenario: Cache entries are style-specific

- **WHEN** identical source text is translated under two different styles
- **THEN** the two results have different cache identities, both remain in the bounded store, and switching back to the first style can reuse its entry
