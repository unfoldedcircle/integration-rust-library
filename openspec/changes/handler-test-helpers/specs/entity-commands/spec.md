## ADDED Requirements

### Requirement: A command handler can be tested alone
With the feature `testing`, the library SHALL offer a handle of an entity of no running driver
whose updates a test can read, as attributes by their names in the Integration API. The other
calls of such a handle SHALL fail as with a stopped driver. The status code of a `CommandError`
SHALL be readable.

#### Scenario: A handler reports a state
- **WHEN** a test runs a switch handler with a test handle and the command on
- **THEN** the test reads an update with `state` `ON`

#### Scenario: The status of an error
- **WHEN** a handler returns `CommandError::NotImplemented`
- **THEN** its status is 501

### Requirement: An entity definition can be read
The library SHALL return the definition of an entity as a Remote receives it in
`available_entities`, without its attributes.

#### Scenario: The features of a switch
- **WHEN** a switch is defined with the feature toggle
- **THEN** its definition has the type `switch` and the features `["toggle"]`
