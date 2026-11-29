# Spec Delta

## MODIFIED Requirements

### Requirement: Translation provider settings
The settings UI SHALL expose translation engine selection with a settings panel per engine type. The `openai` engine keeps its base URL, model, optional API key, streaming toggle, and provider presets, and every other engine exposes its own fields. The UI SHALL validate per-engine fields, apply valid changes without restarting the application, and changing the active engine SHALL NOT clear the translation cache.

#### Scenario: DeepSeek preset
- **WHEN** the user selects the DeepSeek preset
- **THEN** the base URL and model fields are filled with the DeepSeek defaults and any required provider options are enabled

#### Scenario: Custom endpoint
- **WHEN** the user enters a different base URL and model
- **THEN** the fields are validated and subsequent translation requests use them

#### Scenario: Streaming toggle
- **WHEN** the user enables or disables streaming
- **THEN** subsequent requests use the selected mode without restarting the application

#### Scenario: Invalid endpoint
- **WHEN** the base URL or model is empty or malformed
- **THEN** the setting shows an inline error and the previously persisted value remains in effect

#### Scenario: Optional key
- **WHEN** the user leaves the API key empty for a credential-free endpoint
- **THEN** the setting saves and translation can start without an authorization header

#### Scenario: Endpoint change invalidates cache
- **WHEN** the user changes the endpoint or model of the active engine
- **THEN** the cache identity changes, previous entries are not reused under the new identity, and the cache store is not cleared

#### Scenario: Engine type selection
- **WHEN** the user selects a different engine type on the Translation page
- **THEN** that engine's settings panel is shown, the choice is saved, and subsequent translation uses the selected engine without restarting the application

#### Scenario: Per-engine panels
- **WHEN** the user selects the `ollama` or `deepl` engine
- **THEN** the page shows that engine's own fields — server address and model, or authentication key — and hides the `openai` fields

#### Scenario: Engine switch keeps the cache
- **WHEN** the user switches the active engine type
- **THEN** both cache tiers remain populated and entries of the previous engine stay reachable when switching back

## ADDED Requirements

### Requirement: Translation engine fallback ordering
The Translation settings page SHALL let the user enable engines and order them into the fallback chain, showing which engine is primary. The default configuration SHALL contain only the primary engine. A changed chain SHALL apply to subsequent translation without restarting the application.

#### Scenario: Chain order configured
- **WHEN** the user enables several engines and orders them
- **THEN** the first is the primary engine and failures fall through in the displayed order

#### Scenario: Default single engine
- **WHEN** no chain was configured
- **THEN** only the primary engine is enabled and translation behavior is unchanged

#### Scenario: Chain applies live
- **WHEN** the user reorders or disables engines while translation runs
- **THEN** subsequent lines use the new chain without restarting the application

### Requirement: Bergamot model management
The settings UI SHALL provide Bergamot model-package management for the configured language pair: downloading, repairing, and removing packages, mirroring the existing OCR model management. While a required package is missing, the Bergamot engine SHALL be shown as unavailable with an actionable explanation.

#### Scenario: Download package
- **WHEN** the user downloads the model package for the configured language pair
- **THEN** the Bergamot engine becomes usable and the UI shows it as available

#### Scenario: Repair and remove
- **WHEN** the user repairs or removes a model package
- **THEN** the action completes without restarting the application and the availability state updates

#### Scenario: Missing package is visible
- **WHEN** a required model package is absent
- **THEN** the UI marks Bergamot unavailable and explains how to install it
