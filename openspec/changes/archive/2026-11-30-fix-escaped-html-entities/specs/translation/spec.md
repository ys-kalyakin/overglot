# Spec Delta

## ADDED Requirements

### Requirement: HTML character reference normalization
Translated text SHALL be normalized before it is displayed, cached, or reused as context: HTML character references SHALL be replaced by the characters they represent. Named references for dialogue characters, punctuation, and symbols, and numeric references (`&#NN;`, `&#xHH;`) SHALL be decoded. Unknown or malformed references SHALL remain unchanged. Normalization SHALL NOT add HTML rendering; the overlay and history reader remain plain text.

#### Scenario: Escaped angle brackets
- **WHEN** the provider returns a translation containing `&lt;Enter&gt;`
- **THEN** the overlay shows `<Enter>`

#### Scenario: Escaped ampersand and quotes
- **WHEN** the provider returns `Том &amp; Джерри сказал &quot;привет&quot;`
- **THEN** the overlay shows `Том & Джерри сказал "привет"`

#### Scenario: Numeric reference
- **WHEN** the provider returns `It&#39;s here` or `It&#x27;s here`
- **THEN** the overlay shows `It's here`

#### Scenario: Typographic reference
- **WHEN** the provider returns `Стоп&hellip; &laquo;уходи&raquo;`
- **THEN** the overlay shows `Стоп… «уходи»`

#### Scenario: Unknown reference preserved
- **WHEN** the provider returns text containing an unknown or malformed reference such as `&foo;` or a lone `&`
- **THEN** that text is displayed unchanged rather than dropped or partially decoded

#### Scenario: Streamed partial contains a reference
- **WHEN** a streamed delta contains a complete reference such as `&gt;`
- **THEN** the provisional text shows `>` without waiting for the final result

#### Scenario: Streamed partial splits a reference
- **WHEN** a streamed delta ends in the middle of a reference, such as `&g`
- **THEN** the incomplete reference is withheld from the provisional text until a later delta completes it

#### Scenario: Legacy cached translation
- **WHEN** a translation cache hit returns text stored by an earlier version with `&gt;` or `&lt;`
- **THEN** the displayed text is decoded and no provider request is made
