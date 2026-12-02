# Spec Delta

## ADDED Requirements

### Requirement: GigaChat provider settings

The Translation settings page SHALL offer GigaChat as a separate engine with its own settings panel. The panel SHALL show the canonical GigaChat base URL as read-only, a dedicated GigaChat authorization-key field, and a required model selector. Enabling or selecting GigaChat SHALL NOT overwrite the settings of any other engine, and GigaChat SHALL be addable to the fallback chain alongside the OpenAI-compatible engine.

#### Scenario: Select GigaChat

- **WHEN** the user selects GigaChat in the engine list
- **THEN** the panel shows the GigaChat endpoint, authorization-key field, and model selector

#### Scenario: Preserve other engines' settings

- **WHEN** the user switches from GigaChat to another engine and back
- **THEN** the other engine's settings remain unchanged, as do the GigaChat key and model

#### Scenario: GigaChat and OpenAI coexist

- **WHEN** both GigaChat and the OpenAI-compatible engine are enabled
- **THEN** the fallback ordering can contain both and each panel keeps its own settings

#### Scenario: Missing authorization key

- **WHEN** GigaChat is active and no authorization key is configured
- **THEN** the panel shows an actionable credential error and GigaChat translation remains disabled while capture and OCR continue

### Requirement: GigaChat model selector

The GigaChat model selector SHALL offer the known GigaChat chat models and allow a custom model value. The model SHALL be required, SHALL default to `GigaChat-2-Max` when GigaChat is first enabled, and a valid change SHALL apply without restarting the application.

#### Scenario: Known model selected

- **WHEN** the user selects a model from the GigaChat list
- **THEN** the selection is saved and subsequent requests use that model

#### Scenario: Custom model entered

- **WHEN** the user enters a non-empty custom model value
- **THEN** the value is saved and used for subsequent requests

#### Scenario: Empty model rejected

- **WHEN** the user clears the GigaChat model
- **THEN** the panel shows an inline error and the previously persisted model remains in effect

#### Scenario: Default model

- **WHEN** GigaChat is enabled and has no saved model
- **THEN** the selector uses `GigaChat-2-Max`

### Requirement: GigaChat credential masking

The GigaChat authorization key SHALL be treated as a secret: the UI SHALL show only a masked value or its source, and diagnostics and logs SHALL NOT contain the key or an access token. The key MAY be supplied through a GigaChat-specific environment variable or the configuration.

#### Scenario: Stored key is masked

- **WHEN** a GigaChat authorization key is stored or loaded from the environment
- **THEN** the UI shows a masked value or source, never the full key

#### Scenario: Diagnostics redact secrets

- **WHEN** settings or diagnostics are exported
- **THEN** the GigaChat authorization key and OAuth access token are absent

### Requirement: GigaChat model change invalidates cache

Changing the active GigaChat model SHALL change the translation cache identity. Previous entries SHALL remain in the cache store, and switching back to the earlier model SHALL make its entries reachable again.

#### Scenario: Model change

- **WHEN** the user changes the GigaChat model while translation is running
- **THEN** subsequent lookups use the new identity and no cache entry is cleared

#### Scenario: Switch back

- **WHEN** the user switches back to a previously used GigaChat model
- **THEN** entries cached under that model identity are reachable again
