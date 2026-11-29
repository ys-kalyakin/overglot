# Spec Delta

## MODIFIED Requirements

### Requirement: Translation output hygiene
The system SHALL present only the translated subtitle text in the overlay, stripping provider wrappers, code fences, quotes, or explanations. Empty or non-text output SHALL be treated as a failure. While a response is streaming, the overlay MAY show partial translated text, but the line SHALL NOT be marked ready and the partial text SHALL NOT be cached; the final cleaned translation SHALL replace it. A provider response that echoes a translation from the request's previous-line context SHALL NOT be shown as the current line, and a line whose output consists only of such an echo SHALL be discarded without displaying an error marker.

#### Scenario: Extra explanation
- **WHEN** the provider returns an explanation in addition to a translation
- **THEN** only the translated subtitle text is displayed

#### Scenario: Empty response
- **WHEN** the provider returns no usable translation
- **THEN** the system reports a failure and does not display a blank translation

#### Scenario: Partial text is provisional
- **WHEN** the first streamed text arrives before the response is complete
- **THEN** it is displayed as provisional text and the line is not yet marked ready

#### Scenario: Final text replaces partial
- **WHEN** the stream completes
- **THEN** the cleaned final translation replaces the partial text and the line becomes ready

#### Scenario: Context echo
- **WHEN** the provider returns a previous line's translation as the new line's output
- **THEN** that old text is not displayed, and a line whose output is only the echo is discarded without showing a warning marker

#### Scenario: Context echo followed by the real translation
- **WHEN** the provider returns a previous translation followed by the translation of the current line
- **THEN** only the current line's translation is displayed

#### Scenario: Streaming context echo
- **WHEN** a streamed partial is still a prefix of a previous line's translation
- **THEN** the partial is withheld until it diverges or the final cleaned result arrives
