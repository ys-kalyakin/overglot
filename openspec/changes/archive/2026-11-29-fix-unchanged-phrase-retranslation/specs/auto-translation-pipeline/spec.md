# Spec Delta

## ADDED Requirements

### Requirement: Punctuation- and affix-insensitive phrase identity

OCR variants of the newest active line that differ only in punctuation, whitespace, or one short all-uppercase digit-free token at either end SHALL keep the same dialogue line when the remaining alphanumeric content and digits match and the core has at least eight alphanumeric characters. A trailing affix is tolerated only after sentence punctuation.

#### Scenario: Dropped terminal punctuation

- **WHEN** the newest line source is `It's not good Sal.` and OCR reports `It's not good Sal`
- **THEN** the pipeline keeps one dialogue line and one visible slot
- **AND** no translation request is started

#### Scenario: Short uppercase prefix added

- **WHEN** the newest line source is `Eliminate more than 8 targets for a new highscore!` and OCR reports `GIN Eliminate more than 8 targets for a new highscore!`
- **THEN** the pipeline keeps one dialogue line and one visible slot
- **AND** no translation request is started

#### Scenario: Short uppercase suffix added

- **WHEN** the newest line source is `Hahahahahaha!` and OCR reports `Hahahahahaha! HUD`
- **THEN** the pipeline keeps one dialogue line and one visible slot
- **AND** no translation request is started

### Requirement: Phrase identity exclusions

OCR variants that do not meet the phrase-identity conditions, including a digit change, a non-uppercase or digit-bearing affix, more than one affix, a core shorter than eight alphanumeric characters, or genuinely different text, SHALL NOT be suppressed by phrase identity and SHALL proceed through the normal subtitle rules.

#### Scenario: Digit change is a new subtitle

- **WHEN** the newest line source is `Only 10` and OCR reports `Only 9`
- **THEN** a new subtitle candidate is created
- **AND** it is translated independently

#### Scenario: Genuine growth is not phrase identity

- **WHEN** the newest line source is `I don't know` and OCR reports `I don't know why`
- **THEN** the line grows normally and is translated again
- **AND** the phrase-identity suppression is not applied

#### Scenario: Interior text change is a new subtitle

- **WHEN** the newest line source is `Open the door.` and OCR reports `Close the window.`
- **THEN** a new subtitle candidate is created

#### Scenario: Short line with an affix is not phrase identity

- **WHEN** the newest line source is `Hi!` and OCR reports `GIN Hi!`
- **THEN** the variant is not suppressed by phrase identity
- **AND** it is translated again through the normal growth or new-line rules

### Requirement: Phrase identity preserves line state

On a phrase-identity match, the pipeline SHALL refresh the line without changing its revision, translation request, or visible slot, and SHALL use the candidate text with any stripped affix removed as the line source. A re-report that does not match SHALL proceed through the normal growth, jitter, truncation, merge, and new-line rules.

#### Scenario: Punctuation variant updates the source

- **WHEN** the newest line source is `It's not good Sal.` and OCR reports `It's not good Sal`
- **THEN** the line source becomes `It's not good Sal`
- **AND** the line revision and translation request are unchanged

#### Scenario: Stripped affix is not stored

- **WHEN** a variant matches only after a short uppercase affix is stripped
- **THEN** the line source is the candidate text without that affix
- **AND** the affix does not appear in the panel source

#### Scenario: Displayed line is not duplicated

- **WHEN** a phrase-identity variant arrives after the line is already displayed
- **THEN** the line is refreshed in place
- **AND** it does not appear twice in the panel

### Requirement: Phrase variant diagnostics

The pipeline SHALL expose the number of OCR re-reports suppressed by phrase identity and SHALL expose the most recent discard reason. A suppressed variant SHALL increment the counter and report a `phrase` skip reason. A variant that becomes growth, a new subtitle, or a digit-driven retranslation SHALL NOT increment the counter.

#### Scenario: Suppressed punctuation variant

- **WHEN** a punctuation-only re-report of the newest line is suppressed by phrase identity
- **THEN** the phrase-variant counter increases and the skip reason reports `phrase`

#### Scenario: Digit change is not counted

- **WHEN** a re-report changes a digit in the newest line
- **THEN** the phrase-variant counter does not increase

#### Scenario: Growth is not counted

- **WHEN** a re-report grows the newest line
- **THEN** the phrase-variant counter does not increase
