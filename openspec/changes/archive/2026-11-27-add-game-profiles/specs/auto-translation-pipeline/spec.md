# Spec Delta

## ADDED Requirements

### Requirement: Profile switch isolation
When the active game profile changes, the pipeline SHALL reset the dialogue session: it SHALL bump the session generation, cancel in-flight translation requests, clear the line table and display queue, reset the frame gate, and hide the overlay. It SHALL then continue with the new profile's region, languages, game information, and advance mode. It SHALL NOT clear the translation cache, and results from the previous session SHALL NOT be displayed or cached.

#### Scenario: Switch mid-session
- **WHEN** the active profile changes while a line is settling or translating
- **THEN** the current line table and display queue are cleared, in-flight requests are cancelled, the overlay is hidden, and the next frame is processed with the new profile

#### Scenario: Late result from the previous session
- **WHEN** a translation result for the previous profile arrives after the switch
- **THEN** it is discarded and is neither displayed nor cached

#### Scenario: Cache remains available
- **WHEN** the user switches back to a profile and recognizes a line with the same context
- **THEN** the translation cache can satisfy the request without a provider call

#### Scenario: No restart
- **WHEN** the profile switch completes
- **THEN** capture, OCR, translation, and the overlay continue without restarting the application

#### Scenario: Incomplete profile
- **WHEN** the new profile has an unconfirmed region or language pair
- **THEN** the pipeline stays idle and the overlay is hidden until the profile's setup is complete
