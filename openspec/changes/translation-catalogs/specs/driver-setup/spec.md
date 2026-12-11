# Spec Delta

## ADDED Requirements

### Requirement: Messages of the library are translated
The messages the library itself shows in a setup SHALL come from its catalog of
translations, in every language the catalog has: that a value of a page is missing or not
valid, with the id of the field, and that the setup flow failed unexpectedly.

#### Scenario: A flow panics
- **WHEN** a setup flow panics and the user has a German Remote
- **THEN** the error of the setup has a German message
