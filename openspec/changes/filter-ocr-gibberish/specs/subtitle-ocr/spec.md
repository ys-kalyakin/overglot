# Spec Delta

## ADDED Requirements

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
The English lexical plausibility check SHALL use a lexicon bundled with the application. When that lexicon cannot be loaded, OCR SHALL fail open: it SHALL return recognized text and SHALL NOT block OCR or translation. The check SHALL NOT run for Japanese text.

#### Scenario: Lexicon unavailable
- **WHEN** the bundled English lexicon cannot be loaded
- **THEN** English OCR returns its recognized text without lexical rejection and reports a warning in the log

#### Scenario: Japanese text
- **WHEN** the recognized language is Japanese
- **THEN** only the existing character, script, confidence, length, and duplicate filters apply
