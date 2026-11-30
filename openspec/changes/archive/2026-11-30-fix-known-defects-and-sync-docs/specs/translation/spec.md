# Spec Delta

## ADDED Requirements

### Requirement: Sidecar read deadline and recovery
The Bergamot sidecar client SHALL bound every frame read with a finite deadline. When a read exceeds the deadline or the sidecar stops responding, the current request SHALL fail, the sidecar process SHALL be terminated, and a fresh sidecar SHALL be started before another request is sent. A stalled sidecar SHALL NOT block later translation requests.

#### Scenario: Sidecar stops responding
- **WHEN** the sidecar accepts a request but does not produce a reply within the read deadline
- **THEN** the current request fails with an actionable provider error and the sidecar is terminated

#### Scenario: Request after a stalled sidecar
- **WHEN** a later subtitle is translated after a stalled sidecar was terminated
- **THEN** a fresh sidecar is started and the request can complete without waiting on the stalled process

#### Scenario: Partial frame then silence
- **WHEN** the sidecar writes part of a frame and then stops before the frame is complete
- **THEN** the read is abandoned at the deadline instead of hanging, and the sidecar is restarted

## MODIFIED Requirements

### Requirement: Bounded failures
Translation requests SHALL time out within a configurable deadline, defaulting to 5 seconds. On timeout, network error, rate limit, or provider error, the system SHALL surface the failure, SHALL NOT retry indefinitely, and SHALL keep the application responsive. When a fallback chain is configured, an overall per-line deadline SHALL bound every engine attempt for that line together. A streamed request SHALL also bound the time to first content and the idle time between chunks. A streamed response SHALL be complete only after the provider's explicit successful completion signal: `[DONE]`, a final `finish_reason` of `stop`, or Ollama's `done: true`. EOF without that signal, or a terminal finish reason such as `length`, `content_filter`, `tool_calls`, `insufficient_system_resource`, or `aborted`, SHALL be a failure even when partial content arrived, and the partial content SHALL NOT be promoted to the final translation or cached. A stream that ends without usable content SHALL also be a failure.

#### Scenario: Timeout
- **WHEN** the provider does not answer within the deadline
- **THEN** the request is abandoned, the failure is reported, and the next subtitle can still be translated

#### Scenario: Rate limited
- **WHEN** the provider returns a rate-limit or quota error
- **THEN** the system reports it and waits before a bounded retry instead of looping immediately

#### Scenario: Stream stalls
- **WHEN** a streamed response stops delivering content before the final result
- **THEN** the request is abandoned within the configured stream deadline and the failure is reported

#### Scenario: Empty stream
- **WHEN** a streamed response ends without any usable content
- **THEN** the system treats it as a failed translation and does not display a blank result

#### Scenario: Stream ends after partial content
- **WHEN** the provider closes the stream after sending some content but without its completion signal
- **THEN** the line reports a failure, the partial text is not marked ready, and no truncated translation is cached

#### Scenario: Provider truncates the response
- **WHEN** the final choice carries a terminal finish reason other than `stop`, such as `length` or `content_filter`
- **THEN** the line reports a failure, the partial text is not marked ready, and no truncated translation is cached

#### Scenario: Ollama stream ends without done
- **WHEN** an Ollama NDJSON stream closes after content without a final `done: true`
- **THEN** the line reports a failure, the partial text is not marked ready, and no truncated translation is cached

#### Scenario: Chain bounded by the overall deadline
- **WHEN** a line falls through several engines of the fallback chain
- **THEN** all attempts for that line share the overall per-line deadline and the chain cannot extend the visible stall beyond it

### Requirement: Translation output hygiene
The system SHALL present only the translated subtitle text in the overlay, stripping provider wrappers, code fences, quotes, or explanations. The system SHALL strip a trailing explanation only when a blank line or code fence separates it from the translation; a line that begins with a note-like phrase SHALL NOT be removed solely because of that prefix. Empty or non-text output SHALL be treated as a failure. While a response is streaming, the overlay MAY show partial translated text, but the line SHALL NOT be marked ready and the partial text SHALL NOT be cached; the final cleaned translation SHALL replace it. A provider response that echoes a translation from the request's previous-line context SHALL NOT be shown as the current line, and a line whose output consists only of such an echo SHALL be discarded without displaying an error marker.

#### Scenario: Extra explanation
- **WHEN** the provider returns an explanation separated from the translation by a blank line or code fence
- **THEN** only the translated subtitle text is displayed

#### Scenario: Dialogue begins with a note-like phrase
- **WHEN** the translated subtitle is a legitimate line such as `Note: the door is locked`
- **THEN** the full line is displayed and cached unchanged

#### Scenario: Appended note without a separator
- **WHEN** the provider appends `Note: ...` directly on the next line with no blank line or code fence
- **THEN** the line is preserved as subtitle text instead of being removed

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
