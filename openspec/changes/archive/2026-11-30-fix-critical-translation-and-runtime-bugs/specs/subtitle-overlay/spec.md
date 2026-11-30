# Spec Delta

## ADDED Requirements

### Requirement: Identical adjacent translations from distinct lines
The overlay SHALL render every populated slot supplied in panel content, including adjacent slots whose normalized text is identical. It SHALL NOT merge or hide a populated slot solely because its text matches an adjacent slot. Pending placeholders SHALL keep their reserved slots.

#### Scenario: Distinct lines share translated text
- **WHEN** panel content contains two adjacent populated slots with identical normalized text for distinct dialogue lines
- **THEN** the overlay displays both rows in recognition order

#### Scenario: Identical placeholders stay reserved
- **WHEN** two adjacent pending rows both show the dots placeholder
- **THEN** both reserved slots remain displayed

## REMOVED Requirements

### Requirement: Adjacent duplicate translation suppression
**Reason**: It merged rows by normalized text only, hiding a legitimate translation of a different source line.
**Migration**: No user action is required; identical adjacent translations now appear as separate rows.
