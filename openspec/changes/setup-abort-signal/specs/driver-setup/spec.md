## MODIFIED Requirements

### Requirement: A flow can wait for the abort of its setup
A setup flow SHALL be able to wait for the moment its setup is aborted, and to check whether
it is aborted, while it waits for something that is not an answer of the user, also while
its context is lent to another call.

#### Scenario: The user aborts during a search
- **WHEN** a flow searches the network and the user aborts the setup
- **THEN** the flow learns it at once and not at its next question

#### Scenario: The user aborts while the context is lent
- **WHEN** a flow lends its context to a pairing call and the user aborts the setup
- **THEN** the flow learns it at once through the abort signal it took before

### Requirement: A question the flow gave up does not answer the next one
When a flow gives up a question, for example with a timeout, and asks the next one, it SHALL
receive the answer to the next question. A late answer to the question it gave up SHALL be
dropped if it reaches the driver before the next page is sent; after that, an answer of the
other kind of page SHALL be refused, and one of the same kind SHALL count for the next page,
because the answer does not name its page.

#### Scenario: A confirmation with a timeout
- **WHEN** a flow gives up a confirmation after a timeout and asks for a name, and the Remote then answers the confirmation and the name
- **THEN** the flow receives the name

#### Scenario: Two forms
- **WHEN** a flow gives up a form and asks with another form, and the answer to the first form reaches the driver after the second form was sent
- **THEN** the flow receives that answer as the answer to the second form
