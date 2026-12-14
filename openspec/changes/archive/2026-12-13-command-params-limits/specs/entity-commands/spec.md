## ADDED Requirements

### Requirement: A failure of a handler has the error code of the API model
A command whose handler failed for a reason without a status code of its own SHALL be answered
with code 500 and the error code `INTERNAL_ERROR`, the code the UC API model uses for it.

#### Scenario: A handler fails
- **WHEN** a handler returns a failure without a status code of its own
- **THEN** the Remote receives `result` with code 500 and the error code `INTERNAL_ERROR`
