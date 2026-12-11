# Spec Delta

## ADDED Requirements

### Requirement: A flow can wait for the abort of its setup
A setup flow SHALL be able to wait for the moment its setup is aborted, while it waits for
something that is not an answer of the user.

#### Scenario: The user aborts during a search
- **WHEN** a flow searches the network and the user aborts the setup
- **THEN** the flow learns it at once and not at its next question
