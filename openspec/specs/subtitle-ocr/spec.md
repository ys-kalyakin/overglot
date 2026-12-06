# subtitle-ocr Specification

## Purpose

Recognizes Japanese and English subtitle text locally, distinguishes empty frames from text, and produces normalized, filtered text with confidence for translation.

## Requirements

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
The system SHALL assemble recognized boxes into reading order as one subtitle block that preserves physical line boundaries. Each physical line SHALL be normalized for width forms and whitespace separately, sentence punctuation SHALL be preserved, and the block SHALL be deterministic for the same input frame. Distinct lines SHALL be ordered top to bottom and left to right and SHALL retain the separators that identify them.

#### Scenario: Two-line subtitle
- **WHEN** a subtitle occupies two lines in the region
- **THEN** both lines are returned in top-to-bottom reading order as two logical lines of one subtitle block

#### Scenario: Full-width characters
- **WHEN** the recognized text contains full-width Latin letters or digits
- **THEN** each normalized line uses half-width forms suitable for translation and the line boundaries remain unchanged

#### Scenario: Single-line subtitle
- **WHEN** the region contains one physical subtitle line
- **THEN** the returned block contains no artificial line break

### Requirement: Physical line preservation
OCR SHALL preserve the physical line boundaries of each recognized subtitle block. The normalized text SHALL contain every detected line separately in reading order and SHALL NOT concatenate distinct lines into a run-on string. The result SHALL expose enough structure for downstream code to recover the line count without re-detecting text.

#### Scenario: Separator between physical lines
- **WHEN** one detection pass returns two different lines
- **THEN** the returned normalized text contains a line separator between them and not only a space

#### Scenario: Duplicate line within a block
- **WHEN** one detection pass returns two identical physical lines
- **THEN** duplicate suppression keeps one occurrence and the block remains one logical line

#### Scenario: Different lines are not merged by duplicate suppression
- **WHEN** one detection pass returns two different lines with overlapping boxes
- **THEN** both lines remain in the block in reading order

### Requirement: OCR model availability
Recognition SHALL work only when the configured models are present and verified. On first run the system SHALL obtain models from a bundled source or a verified download and SHALL report download, checksum, or load failures without starting translation. Before every load, the system SHALL re-verify each model file's size and SHA-256; a previously ready status or a matching file size alone SHALL NOT authorize loading.

#### Scenario: First-run download
- **WHEN** the required models are absent and a download is permitted
- **THEN** the system downloads them, verifies integrity, and enables OCR only after verification succeeds

#### Scenario: Checksum mismatch
- **WHEN** a downloaded model fails integrity verification
- **THEN** the model is rejected, OCR remains unavailable, and the user can retry the download

#### Scenario: Offline first run
- **WHEN** models are absent, none are bundled, and the machine is offline
- **THEN** the system explains that OCR models are required and does not start the translation pipeline

#### Scenario: Model changed after installation
- **WHEN** a model file changes after it was verified but keeps the same byte size
- **THEN** the next load fails checksum verification, OCR remains unavailable, and the user can run repair

#### Scenario: Corrupt model at load
- **WHEN** the configured models pass the presence and size check but fail SHA-256 verification
- **THEN** the system reports a checksum failure and does not start OCR with the corrupt file

### Requirement: Recognition does not block capture
OCR SHALL run without blocking frame sampling, overlay updates, or the settings UI, and SHALL report per-frame recognition timing and outcome in diagnostics.

#### Scenario: Slow recognition
- **WHEN** a recognition run takes longer than the sampling interval
- **THEN** frame sampling continues and the pipeline processes the most recent frame rather than blocking

#### Scenario: Diagnostics
- **WHEN** diagnostics are enabled
- **THEN** each recognition run records its duration, text presence, confidence, and result

### Requirement: Plausible subtitle characters
Before returning recognized text, OCR SHALL reject a line that contains control, private-use, or replacement characters, that is dominated by symbols or punctuation rather than letters, kana, or ideographs, or that consists of degenerate character repetition. A rejected line SHALL NOT reach translation. A natural long dialogue line SHALL NOT be treated as degenerate repetition merely because it uses a small alphabet.

#### Scenario: Background noise
- **WHEN** the subtitle region contains no readable text and OCR produces only implausible character fragments
- **THEN** the OCR result is no text and no translation request is made

#### Scenario: Symbol garbage
- **WHEN** a recognized line consists mostly of arbitrary symbols rather than letters, kana, ideographs, or allowed dialogue punctuation
- **THEN** the line is rejected

#### Scenario: Degenerate repetition
- **WHEN** a recognized line is a long repetition of one or two characters that does not form a credible subtitle
- **THEN** the line is rejected

#### Scenario: Long natural dialogue
- **WHEN** a long English sentence uses a normal alphabet but only a small set of distinct characters
- **THEN** the line is kept and can be translated instead of being rejected as degenerate repetition

### Requirement: Language-compatible subtitle text
OCR SHALL apply a language-specific allowed-character set after inferring or reading the source language. A line dominated by scripts unrelated to the active Japanese or English mode SHALL be rejected, while Latin names, numbers, and mixed-script names inside Japanese text SHALL be preserved.

#### Scenario: Mixed-script name
- **WHEN** Japanese subtitle text contains a Latin character name or a number
- **THEN** the name or number is preserved and the line is not rejected for mixing scripts

#### Scenario: Wrong script
- **WHEN** the configured source language is Japanese or English and a line consists predominantly of unrelated scripts with no credible subtitle content
- **THEN** the line is rejected

### Requirement: Preserved valid subtitle content
The plausibility filter SHALL preserve valid short interjections, names, numbers, and recognized dialogue-punctuation patterns used for silence, hesitation, or emphasis, provided they meet the configured confidence and minimum-length criteria.

#### Scenario: Valid short line
- **WHEN** the region contains a short but valid subtitle such as a two-character interjection
- **THEN** the line is preserved and can be translated

#### Scenario: Dialogue punctuation
- **WHEN** a recognized line is a recognized silence, hesitation, or emphasis pattern made only of dialogue punctuation
- **THEN** the line is preserved when it otherwise meets the confidence and length criteria

### Requirement: No text after filtering
When every candidate line in a recognition pass is rejected by the plausibility filter, the pass SHALL return the explicit no-text outcome and SHALL NOT trigger translation.

#### Scenario: Rejected text is not translated
- **WHEN** all recognized lines in a pass are rejected by the plausibility filter
- **THEN** the pass returns no text and no translation is requested

### Requirement: Duplicate recognition suppression
When one recognition pass yields multiple lines with the same normalized text, OCR SHALL return at most one occurrence and SHALL prefer the detection with the highest confidence. When overlapping detection boxes contain near-identical text, OCR SHALL keep the highest-confidence occurrence. Lines with different text SHALL NOT be merged solely because their boxes overlap.

#### Scenario: Duplicate detection boxes
- **WHEN** the same subtitle line is detected twice in one frame with identical normalized text
- **THEN** only one copy is included in the recognized text

#### Scenario: Overlapping near-duplicates
- **WHEN** two overlapping boxes contain nearly identical OCR text
- **THEN** the higher-confidence occurrence is kept and the other is discarded

#### Scenario: Two-line subtitle
- **WHEN** a subtitle occupies two lines with different text
- **THEN** both lines are preserved in reading order

#### Scenario: Overlapping different text
- **WHEN** two overlapping boxes contain clearly different text
- **THEN** both candidates remain available for reading-order assembly rather than one being dropped as a duplicate

### Requirement: English lexical plausibility
Before returning English recognized text, OCR SHALL reject a subtitle block whose alphabetic content is not credible natural language. The check SHALL reject only when multiple independent garbage signals agree, and SHALL be biased toward preserving text that contains a recognizable lexical anchor. A rejected block SHALL produce no text and SHALL NOT trigger translation.

#### Scenario: Texture hallucination
- **WHEN** English OCR returns a block such as `IFONFSFNTINFI` or `AMRUL ANCE` that has no recognizable words, names, or function words
- **THEN** the block is rejected and the OCR result is no text

#### Scenario: World text mixed with gibberish
- **WHEN** English OCR returns a block such as `LC9028 IFONFSFNTINFI` or `LCOOG TAYI`
- **THEN** the block is rejected and no translation request is made

#### Scenario: Valid dialogue with known words
- **WHEN** English OCR returns `Take out the Sindacco saboteurs!` or `Watchyourself!`
- **THEN** the block is returned as recognized text

#### Scenario: Valid dialogue with an unknown proper name
- **WHEN** English OCR returns a line whose only uncommon word is a capitalized character or place name, such as `Toni? It's JD.`
- **THEN** the block is preserved as recognized text

### Requirement: Preserved English subtitle content
The English lexical plausibility check SHALL preserve short interjections, numbers, dialogue punctuation, proper names, and OCR-glued words that form recognizable subtitle content, provided they meet the existing confidence and minimum-length criteria.

#### Scenario: OCR-glued words
- **WHEN** OCR joins words without spaces, such as `TakeSalvatorehome.` or `GetthetruckawavfromtheCasino!`
- **THEN** the words are recognized as a valid subtitle and the block is preserved

#### Scenario: Short valid content
- **WHEN** the recognized block is a short interjection, a number, or a recognized dialogue-punctuation pattern
- **THEN** the block is not rejected by the English lexical check

#### Scenario: Two-line subtitle with one uncommon line
- **WHEN** a valid two-line subtitle contains a second line made of a single uncommon word such as `saboteurs!`
- **THEN** the block is evaluated as a whole and the line is preserved

### Requirement: Lexicon availability and fail-open behavior
The English lexical plausibility check SHALL use an English dictionary installed on the local machine from a pinned, checksum-verified upstream archive downloaded on first start. When that dictionary is not yet installed or cannot be loaded, OCR SHALL fail open: it SHALL return recognized text and SHALL NOT block OCR or translation. The check SHALL NOT run for Japanese text.

#### Scenario: Lexicon unavailable
- **WHEN** the English dictionary cannot be loaded because it is not yet installed, unreadable, or failed verification
- **THEN** English OCR returns its recognized text without lexical rejection and reports a warning in the log

#### Scenario: Japanese text
- **WHEN** the recognized language is Japanese
- **THEN** only the existing character, script, confidence, length, and duplicate filters apply

### Requirement: Lexicon installation
The system SHALL install the English dictionary on first start, or on the first OCR use that needs it, from the upstream archive URL pinned in the application manifest, verifying the archive against the pinned size and SHA-256 and installing its dictionary files atomically under the local data directory. When a matching archive is already installed, the system SHALL NOT access the network for the lexicon.

#### Scenario: First-start installation succeeds
- **WHEN** the application starts with no installed dictionary and the pinned upstream archive is reachable
- **THEN** the archive is downloaded, verified against the pinned size and SHA-256, and its dictionary files are installed atomically, and the English gibberish filter becomes active

#### Scenario: Already installed
- **WHEN** the application starts and the installed dictionary matches the pinned size and checksum
- **THEN** it is loaded without any network access

#### Scenario: No user data in the request
- **WHEN** the dictionary archive is downloaded
- **THEN** the request contains no user content, captured data, or identifiers beyond standard client identification

### Requirement: Lexicon installation failures
A failed or interrupted dictionary download SHALL leave no partially installed dictionary and SHALL NOT block OCR; the system SHALL retry the installation on a later start while the previous artifact remains absent.

#### Scenario: Checksum mismatch
- **WHEN** a downloaded dictionary archive does not match the pinned size or SHA-256
- **THEN** the archive is discarded, no dictionary is installed from it, OCR fails open, and a later start retries the installation

#### Scenario: Offline first start
- **WHEN** the application starts with no installed dictionary and the archive cannot be downloaded
- **THEN** OCR fails open with a logged warning, recognition and translation continue, and the installation is retried on a later start

### Requirement: Recognized block geometry

The OCR result SHALL expose every retained detection as a block with normalized text,
confidence, and a frame-local bounding rectangle, grouping only horizontally adjacent
detections on one physical line. The block list SHALL be in reading order and SHALL
represent the same retained detections as the assembled text. Coordinates SHALL use
captured-frame pixels and the frame origin; no block SHALL be created for text rejected
by filtering or duplicate suppression.

#### Scenario: Multiple physical lines

- **WHEN** a frame contains two retained physical text lines
- **THEN** the result contains the assembled text and two blocks in reading order
- **AND** each block has a finite rectangle inside the frame

#### Scenario: Rejected text has no block

- **WHEN** a detection is rejected by confidence, minimum length, plausibility, custom
  filtering, or duplicate suppression
- **THEN** no block is exposed for that detection

#### Scenario: Adjacent fragments form one block

- **WHEN** OCR splits one label into horizontally adjacent boxes on the same line
- **THEN** those boxes form one block with a combined rectangle

#### Scenario: Separate labels stay separate

- **WHEN** two independent labels share a vertical position but have a visible
  horizontal gap
- **THEN** they are exposed as separate blocks
- **AND** neither block covers the other label

#### Scenario: Retained detections are represented

- **WHEN** several blocks are retained
- **THEN** every retained detection contributes to exactly one block and to the
  assembled text
- **AND** no rejected detection contributes to either

#### Scenario: Coordinates are frame-local

- **WHEN** OCR runs on a region offset from the monitor origin
- **THEN** block coordinates are relative to the captured frame, not the monitor

### Requirement: Block geometry availability

The assembled text SHALL remain available when block geometry is absent. In-place
consumers SHALL require geometry and SHALL NOT synthesize positions for text that has
no retained block.

#### Scenario: Geometry absent

- **WHEN** OCR returns assembled text without block geometry
- **THEN** panel mode can still use the assembled text
- **AND** in-place mode does not invent block positions

#### Scenario: Geometry available without re-detection

- **WHEN** a downstream consumer receives a result with blocks
- **THEN** it can place each block without running OCR again

### Requirement: Adaptive recognition scheduling
OCR SHALL schedule recognition from subtitle activity rather than at the capture rate. It SHALL dispatch when the subtitle band changes, SHALL lock while recognized text is stable, and SHALL back off to a bounded probe interval while no text is present. A queued frame that is no longer the most recent SHALL be dropped instead of running OCR on stale content.

#### Scenario: Stable text
- **WHEN** consecutive recognition passes return the same text and the subtitle band stops changing
- **THEN** OCR stops running until the band changes or sub-threshold band motion makes a stable-text probe due

#### Scenario: New line during lock
- **WHEN** the subtitle band changes while OCR is locked on stable text
- **THEN** OCR runs on the newest frame and any older queued frame is discarded

#### Scenario: No text backoff
- **WHEN** consecutive recognition passes return no text
- **THEN** OCR probes at most once per second instead of running at the capture rate

#### Scenario: Background motion
- **WHEN** the game animates outside the current subtitle band and the recognized text is stable
- **THEN** no OCR pass is dispatched

#### Scenario: Recognition in flight
- **WHEN** a recognition pass is running and newer frames arrive
- **THEN** at most the newest frame is kept for the next pass and the pipeline does not immediately re-dispatch the frame that just completed

#### Scenario: Continuous band changes
- **WHEN** the subtitle band changes on every captured frame
- **THEN** OCR runs at most one pass at a time and never faster than one capture interval

### Requirement: Subtitle band focus
The change gate SHALL compare a horizontal band occupied by the last recognized blocks plus one line-height of margin, and SHALL NOT treat motion outside that band as a subtitle change. When no blocks are available, the gate SHALL compare the whole subtitle region.

#### Scenario: Animated background under stable text
- **WHEN** the last recognized line stays in place while the background moves outside its band
- **THEN** the gate reports no subtitle change

#### Scenario: New line in the same band
- **WHEN** a new subtitle line replaces the previous line inside the band
- **THEN** the gate reports a subtitle change and releases the lock

#### Scenario: Two-line subtitle growth
- **WHEN** a one-line subtitle grows to two lines
- **THEN** the one-line margin covers the new line and the gate reports the change

#### Scenario: No previous blocks
- **WHEN** no recognized blocks are available, including after a no-text result
- **THEN** the gate compares the whole subtitle region

### Requirement: Detector input limit
OCR SHALL accept a configured long-side limit for the detector input, defaulting to 960 pixels. A lower limit SHALL be used only when the Japanese and English fixture corpus keeps the same accepted text and block coverage. An invalid value SHALL be rejected and the previous value kept.

#### Scenario: Default detector limit
- **WHEN** no detector limit is configured
- **THEN** OCR uses 960 pixels for the detector's long side

#### Scenario: Reduced limit is quality-gated
- **WHEN** a lower limit such as 736 or 640 is proposed
- **THEN** it is adopted only if every fixture in the Japanese and English corpus keeps its accepted text and block coverage

#### Scenario: Quality regression
- **WHEN** a lower limit drops accepted text or block coverage on any fixture
- **THEN** the default remains 960 and the lower value is not enabled

#### Scenario: Invalid limit
- **WHEN** the configured limit is zero or outside the supported range
- **THEN** the system rejects it and keeps the previous valid limit

### Requirement: Optional contrast-normalized OCR input
When the active profile enables OCR contrast enhancement, the system SHALL convert the OCR input frame to grayscale and stretch its contrast before detection. The original captured frame SHALL remain in use for change detection, background-plate classification, and overlay geometry. Recognition results SHALL use the same frame-local coordinates as the original frame.

#### Scenario: Disabled path is unchanged
- **WHEN** the active profile disables OCR contrast enhancement
- **THEN** the captured frame is passed to recognition without contrast preprocessing

#### Scenario: Low-contrast line recovered
- **WHEN** a light subtitle line over a bright patterned background is missed by raw detection but is readable after contrast normalization
- **THEN** enabling OCR contrast enhancement recognizes the line and its text can be translated

#### Scenario: Geometry is preserved
- **WHEN** OCR contrast enhancement is enabled
- **THEN** each recognized block rectangle refers to the same frame coordinates as it would with raw input

#### Scenario: Preprocessing failure falls back
- **WHEN** contrast normalization cannot be applied to a frame
- **THEN** the system uses the raw frame for that recognition pass, reports a warning, and keeps the pipeline running

#### Scenario: Original frame remains authoritative
- **WHEN** OCR contrast enhancement is enabled
- **THEN** change detection, background-plate grouping, and overlay placement use the untouched captured frame
