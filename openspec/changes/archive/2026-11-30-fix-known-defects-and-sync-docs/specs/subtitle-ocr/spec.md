# Spec Delta

## MODIFIED Requirements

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
