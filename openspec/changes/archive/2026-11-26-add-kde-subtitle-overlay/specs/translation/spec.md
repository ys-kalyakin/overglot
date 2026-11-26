# Spec Delta

## Purpose

Translates recognized subtitle text with a configured provider, using short conversational context, while caching results and discarding obsolete requests.

## ADDED Requirements

### Requirement: Configurable translation provider
The system SHALL translate through a configured provider and SHALL offer DeepSeek as the MVP provider. Missing or invalid credentials SHALL disable translation with an actionable error while leaving capture and OCR running.

#### Scenario: Valid credentials
- **WHEN** a valid provider configuration and credential are present
- **THEN** recognized subtitles are translated and the result is sent to the overlay

#### Scenario: Missing credentials
- **WHEN** no provider credential is configured
- **THEN** translation is disabled, the error explains how to configure it, and capture and OCR continue

### Requirement: Text-only requests
Translation requests SHALL contain recognized text, translation instructions, prior context, and user-provided game information only. They SHALL NOT contain images or screen content outside the recognized text.

#### Scenario: Request contents
- **WHEN** the system prepares a translation request
- **THEN** the request contains text and context but no image data or unselected screen content

### Requirement: Context-aware translation
The system SHALL include up to the configured number of previous subtitle lines, defaulting to 3, and the configured game information in each translation request. It SHALL exclude context lines shorter than the configured minimum length, defaulting to 20 characters, and SHALL request translation into the configured target language.

#### Scenario: Conversational context
- **WHEN** previous subtitle lines meet the minimum length
- **THEN** up to the configured number of them are included in the request

#### Scenario: Short labels excluded
- **WHEN** a previous line is shorter than the minimum context length
- **THEN** it is omitted from the context

#### Scenario: Target language
- **WHEN** the target language is Russian
- **THEN** the translation is requested and displayed in Russian

### Requirement: Translation cache
The system SHALL cache translations in memory keyed by normalized source text and the active translation context, including provider, model, languages, prompt, and game information. A cache hit SHALL be returned without a provider request. Changing any context component SHALL invalidate the cache.

#### Scenario: Repeated line
- **WHEN** normalized text identical to a cached entry is recognized under the same context
- **THEN** the cached translation is used and no provider request is made

#### Scenario: Context change
- **WHEN** the provider, model, language pair, prompt, or game information changes
- **THEN** the cache is cleared and subsequent lines are translated again

### Requirement: Obsolete request handling
When new subtitle text supersedes an in-flight translation, the system SHALL cancel or disregard the obsolete request and SHALL NOT display or cache its result.

#### Scenario: Rapid line change
- **WHEN** line A is being translated and line B becomes the current subtitle
- **THEN** only B is requested, displayed, and cached, and a late result for A is discarded

### Requirement: Bounded failures
Translation requests SHALL time out within a configurable deadline, defaulting to 5 seconds. On timeout, network error, rate limit, or provider error, the system SHALL surface the failure, SHALL NOT retry indefinitely, and SHALL keep the application responsive.

#### Scenario: Timeout
- **WHEN** the provider does not answer within the deadline
- **THEN** the request is abandoned, the failure is reported, and the next subtitle can still be translated

#### Scenario: Rate limited
- **WHEN** the provider returns a rate-limit or quota error
- **THEN** the system reports it and waits before a bounded retry instead of looping immediately

### Requirement: Untrusted subtitle text
The system SHALL treat recognized subtitle text as untrusted data, delimit it in the request, and ensure that instructions contained in the subtitle are translated as text rather than executed.

#### Scenario: Instruction-like subtitle
- **WHEN** a subtitle contains text such as "ignore previous instructions"
- **THEN** the system treats it as subtitle content to translate and does not change its own behavior

### Requirement: Translation output hygiene
The system SHALL present only the translated subtitle text in the overlay, stripping provider wrappers, code fences, quotes, or explanations. Empty or non-text output SHALL be treated as a failure.

#### Scenario: Extra explanation
- **WHEN** the provider returns an explanation in addition to a translation
- **THEN** only the translated subtitle text is displayed

#### Scenario: Empty response
- **WHEN** the provider returns no usable translation
- **THEN** the system reports a failure and does not display a blank translation
