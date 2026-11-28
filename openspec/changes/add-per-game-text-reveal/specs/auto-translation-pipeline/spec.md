# Spec Delta

## MODIFIED Requirements

### Requirement: Settling and typewriter handling
Before translating new text, the pipeline SHALL wait until the text has been stable for the effective settle time. The active profile's text reveal mode SHALL select the effective values: `instant` uses zero for both waits, and `typewriter` uses the configured settle time (default 0.5 seconds) and growth time. A zero wait SHALL confirm the line on the next pipeline tick. A growing typewriter line SHALL wait until the sentence ends or the growth time passes.

#### Scenario: Instant subtitle
- **WHEN** a typewriter profile uses the default settle time and a complete subtitle appears at once
- **THEN** it is translated after it has been stable for the settle time

#### Scenario: Instant text with settle disabled
- **WHEN** the effective settle time is 0 and a complete subtitle appears at once
- **THEN** the line is confirmed on the next pipeline tick and translation starts without a settle wait

#### Scenario: Instant profile
- **WHEN** the active profile's mode is `instant` and a complete subtitle appears at once
- **THEN** the line is confirmed on the next pipeline tick without a settle wait

#### Scenario: Instant profile growth
- **WHEN** the active profile's mode is `instant` and a recognized line grows
- **THEN** the updated line is confirmed on the next tick and translated without a growth wait

#### Scenario: Typewriter profile waits
- **WHEN** the active profile's mode is `typewriter` and a line grows before the sentence ends
- **THEN** the effective growth wait is the global growth time

#### Scenario: Missing mode
- **WHEN** the active profile has no text reveal mode
- **THEN** the effective settle and growth waits are the global configured values

#### Scenario: Typewriter reveal
- **WHEN** the text changes from a partial line to a longer version of the same line
- **THEN** the pipeline waits and translates the completed line once instead of translating each prefix

#### Scenario: Mid-sentence pause
- **WHEN** typing pauses on a comma or ellipsis without ending the sentence
- **THEN** the pipeline waits the growth settle time before translating

#### Scenario: Growth wait disabled
- **WHEN** the effective growth wait is 0 and a line grows
- **THEN** the line is confirmed on the next tick without an additional growth wait

#### Scenario: Profile switch changes timing
- **WHEN** the active profile changes from `instant` to `typewriter` or back
- **THEN** subsequent lines use the new effective waits without restarting the application

### Requirement: Profile switch isolation
When the active game profile changes, the pipeline SHALL reset the dialogue session: it SHALL bump the session generation, cancel in-flight translation requests, clear the line table and display queue, reset the frame gate, and hide the overlay. It SHALL then continue with the new profile's region, languages, game information, advance mode, and text reveal mode. It SHALL NOT clear the translation cache, and results from the previous session SHALL NOT be displayed or cached.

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
