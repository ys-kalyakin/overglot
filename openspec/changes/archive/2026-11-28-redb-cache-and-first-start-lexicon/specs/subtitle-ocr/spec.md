# Spec Delta

## MODIFIED Requirements

### Requirement: Lexicon availability and fail-open behavior
The English lexical plausibility check SHALL use an English dictionary installed on the local machine from a pinned, checksum-verified upstream archive downloaded on first start. When that dictionary is not yet installed or cannot be loaded, OCR SHALL fail open: it SHALL return recognized text and SHALL NOT block OCR or translation. The check SHALL NOT run for Japanese text.

#### Scenario: Lexicon unavailable
- **WHEN** the English dictionary cannot be loaded because it is not yet installed, unreadable, or failed verification
- **THEN** English OCR returns its recognized text without lexical rejection and reports a warning in the log

#### Scenario: Japanese text
- **WHEN** the recognized language is Japanese
- **THEN** only the existing character, script, confidence, length, and duplicate filters apply

## ADDED Requirements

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
