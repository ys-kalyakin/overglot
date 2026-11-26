# Spec Delta

## Purpose

Recognizes Japanese and English subtitle text locally, distinguishes empty frames from text, and produces normalized, filtered text with confidence for translation.

## ADDED Requirements

### Requirement: Local-only image processing
The system SHALL perform OCR entirely on the local machine and SHALL NOT transmit captured images or image-derived data to any remote service. Only recognized text may leave the device.

#### Scenario: Offline recognition
- **WHEN** the machine has no network connection
- **THEN** OCR still recognizes subtitles from captured frames and the system reports only translation as unavailable

#### Scenario: Remote boundary
- **WHEN** a translation request is prepared
- **THEN** it contains recognized text and context but no image data

### Requirement: Japanese and English recognition
The system SHALL recognize horizontal Japanese and English subtitle text with one configured OCR engine and SHALL support source-language modes `auto`, `ja`, and `en`. In `auto` mode it SHALL classify the recognized script and report the inferred language.

#### Scenario: Japanese subtitle
- **WHEN** the region contains Japanese text in `auto` mode
- **THEN** the recognized text is returned and the inferred language is `ja`

#### Scenario: English subtitle
- **WHEN** the region contains English text in `auto` mode
- **THEN** the recognized text is returned and the inferred language is `en`

#### Scenario: Mixed script
- **WHEN** Japanese text contains Latin names or numbers
- **THEN** the inferred language remains `ja` and the Latin content is preserved in the text

### Requirement: Explicit no-text result
When no text region meets the configured presence criteria, the OCR result SHALL explicitly report absence of text and SHALL NOT synthesize or return placeholder text.

#### Scenario: Blank region
- **WHEN** the subtitle region contains no readable text
- **THEN** OCR reports no text and no translation is requested

#### Scenario: Fade or transition
- **WHEN** subtitles are fading in or out and are not yet readable
- **THEN** OCR reports no text or low-confidence fragments that are filtered out

### Requirement: Confidence and fragment filtering
Each recognized line SHALL carry a confidence value. The system SHALL discard lines below the configured confidence threshold and fragments shorter than the configured minimum length before handing text to translation.

#### Scenario: Low-confidence noise
- **WHEN** a detected region has confidence below the configured threshold
- **THEN** the line is discarded and does not trigger translation

#### Scenario: Too-short fragment
- **WHEN** a recognized fragment is shorter than the configured minimum length
- **THEN** the fragment is discarded and does not appear in the subtitle text

### Requirement: Reading-order assembly and normalization
The system SHALL assemble recognized boxes into reading order, merge them into one subtitle text, normalize width forms and whitespace, and preserve sentence punctuation. The output SHALL be deterministic for the same input frame.

#### Scenario: Two-line subtitle
- **WHEN** a subtitle occupies two lines in the region
- **THEN** the lines are merged in reading order into one text block

#### Scenario: Full-width characters
- **WHEN** the recognized text contains full-width Latin letters or digits
- **THEN** the normalized text uses half-width forms suitable for translation

### Requirement: OCR model availability
Recognition SHALL work only when the configured models are present and verified. On first run the system SHALL obtain models from a bundled source or a verified download and SHALL report download, checksum, or load failures without starting translation.

#### Scenario: First-run download
- **WHEN** the required models are absent and a download is permitted
- **THEN** the system downloads them, verifies integrity, and enables OCR only after verification succeeds

#### Scenario: Checksum mismatch
- **WHEN** a downloaded model fails integrity verification
- **THEN** the model is rejected, OCR remains unavailable, and the user can retry the download

#### Scenario: Offline first run
- **WHEN** models are absent, none are bundled, and the machine is offline
- **THEN** the system explains that OCR models are required and does not start the translation pipeline

### Requirement: Recognition does not block capture
OCR SHALL run without blocking frame sampling, overlay updates, or the settings UI, and SHALL report per-frame recognition timing and outcome in diagnostics.

#### Scenario: Slow recognition
- **WHEN** a recognition run takes longer than the sampling interval
- **THEN** frame sampling continues and the pipeline processes the most recent frame rather than blocking

#### Scenario: Diagnostics
- **WHEN** diagnostics are enabled
- **THEN** each recognition run records its duration, text presence, confidence, and result
