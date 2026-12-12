## ADDED Requirements

### Requirement: A question the flow gave up does not answer the next one
When a flow gives up a question, for example with a timeout, and asks the next one, it SHALL
receive the answer to the next question. A late answer to the question it gave up SHALL be
dropped.

#### Scenario: A confirmation with a timeout
- **WHEN** a flow gives up a confirmation after a timeout and asks for a name, and the Remote then answers the confirmation and the name
- **THEN** the flow receives the name
