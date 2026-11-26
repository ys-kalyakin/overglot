# Spec Delta

## Purpose

Runs the automatic capture-to-overlay loop without user input and decides when subtitle text is new, settled, duplicate, stale, or absent.

## ADDED Requirements

### Requirement: Automatic operation
When a valid configuration and capture permission exist, the system SHALL start the translation loop automatically without requiring a hotkey or a manual start action. Manual pause and resume SHALL remain available.

#### Scenario: Launch with saved configuration
- **WHEN** the application starts with a saved region, provider credential, and a usable capture session
- **THEN** capture, OCR, and translation begin automatically and translations appear without further user action

#### Scenario: Incomplete configuration
- **WHEN** the region or provider credential is missing
- **THEN** the pipeline does not run translations and the settings UI shows what is needed

### Requirement: Changed-frame gating
The pipeline SHALL run OCR only when the captured region differs from the last frame submitted to OCR, using a pixel tolerance that ignores compression and dithering noise but detects glyph changes.

#### Scenario: Static subtitle
- **WHEN** the region is unchanged between samples
- **THEN** no OCR run occurs

#### Scenario: New subtitle
- **WHEN** a subtitle appears or changes
- **THEN** the changed frame is submitted to OCR

#### Scenario: Sub-threshold noise
- **WHEN** only dithering, video noise, or a blinking cursor within tolerance changes
- **THEN** the frame is treated as unchanged and OCR is skipped

### Requirement: Settling and typewriter handling
Before translating new text, the pipeline SHALL wait until the text has been stable for the configured settle time, defaulting to 0.5 seconds. If the text is still growing as in a typewriter reveal, it SHALL wait until the sentence ends or the configured extra settle time passes.

#### Scenario: Instant subtitle
- **WHEN** a complete subtitle appears at once
- **THEN** it is translated after it has been stable for the settle time

#### Scenario: Typewriter reveal
- **WHEN** the text changes from a partial line to a longer version of the same line
- **THEN** the pipeline waits and translates the completed line once instead of translating each prefix

#### Scenario: Mid-sentence pause
- **WHEN** typing pauses on a comma or ellipsis without ending the sentence
- **THEN** the pipeline waits the extra settle time before translating

### Requirement: Duplicate suppression
When current normalized text is identical to the last translated text or similar above the configured similarity threshold, the pipeline SHALL reuse the existing translation and SHALL NOT issue a new translation request.

#### Scenario: Repeated line
- **WHEN** a previously translated subtitle reappears under the same context
- **THEN** the cached translation is shown without a new request

#### Scenario: OCR jitter
- **WHEN** OCR output differs only by small noise above the similarity threshold
- **THEN** it is treated as the same subtitle and is not retranslated

#### Scenario: Genuine change
- **WHEN** the text differs beyond the similarity threshold
- **THEN** it is treated as a new subtitle and translated

### Requirement: Stale translation policy
When new source text appears, the pipeline SHALL hide the previous translation immediately by default. When source text disappears, it SHALL keep the last translation for the configured linger time, defaulting to 2.5 seconds, and then hide it unless the user configured it to remain.

#### Scenario: New line replaces old
- **WHEN** a new subtitle is recognized while an older translation is displayed
- **THEN** the older translation is hidden before the new one is shown

#### Scenario: Subtitle cleared
- **WHEN** OCR reports no text
- **THEN** the last translation lingers for the configured time and then disappears

#### Scenario: Linger disabled
- **WHEN** the linger time is configured to zero
- **THEN** the translation is hidden as soon as the source text disappears

### Requirement: Pause and resume
Pausing SHALL stop frame sampling, OCR, and translation requests, hide the overlay, and preserve cached translations and context. Resuming SHALL continue without restarting the application.

#### Scenario: Pause
- **WHEN** the user pauses from the tray
- **THEN** no OCR or translation work occurs and the overlay is hidden

#### Scenario: Resume
- **WHEN** the user resumes from the tray
- **THEN** sampling restarts and the next new subtitle is translated normally

### Requirement: Recovery and diagnostics
The pipeline SHALL survive OCR, translation, or overlay errors without exiting, SHALL report the failing stage, and SHALL continue processing later frames. It SHALL expose diagnostics including frame timing, OCR duration, translation duration, and skip reasons.

#### Scenario: OCR failure
- **WHEN** a recognition run fails
- **THEN** the error is reported and later frames are still processed

#### Scenario: Translation failure
- **WHEN** a translation request fails
- **THEN** the overlay follows the stale policy and a later subtitle is still translated

#### Scenario: Diagnostics
- **WHEN** diagnostics are enabled
- **THEN** each pipeline step records why a frame was skipped or processed and how long each stage took
