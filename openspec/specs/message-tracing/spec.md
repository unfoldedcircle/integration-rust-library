# message-tracing Specification

## Purpose

Lets a driver developer see the Integration API messages a driver exchanges with a Remote in the
log, without the log ever containing a secret.

## Requirements

### Requirement: Message tracing is selectable by direction
A driver developer SHALL be able to switch message tracing off (the default), on for incoming
messages, on for outgoing messages, or on for both. A traced message SHALL be logged at debug
level on the log target `ucr_integration::msg`, with its direction and the connection it belongs
to.

#### Scenario: Tracing incoming messages only
- **WHEN** tracing is set to incoming and a Remote sends a request that the driver answers
- **THEN** the request is logged on `ucr_integration::msg` and the response is not

#### Scenario: Tracing is off
- **WHEN** tracing is off and messages are exchanged
- **THEN** nothing is logged on `ucr_integration::msg`

### Requirement: Traced messages contain no secrets
In a traced message the driver SHALL replace the values of the keys `token`, `access_token`,
`refresh_token`, `password`, `pin` and `client_secret`, and every value inside `setup_data` and
`input_values`, with `***`. It SHALL shorten a string longer than 256 characters to its
length.

#### Scenario: An auth request
- **WHEN** a Remote sends an `auth` request with the token `s3cret` while incoming tracing is on
- **THEN** the logged message contains `***` and does not contain `s3cret`

#### Scenario: Setup values
- **WHEN** a traced message has `input_values` with a field `api_key`
- **THEN** the logged value of `api_key` is `***`

### Requirement: Message contents are logged nowhere else
Outside message tracing the driver SHALL NOT log the content of a message, only its message
name, kind, ids and size.

#### Scenario: A malformed message with tracing off
- **WHEN** a Remote sends a malformed message that contains a token while tracing is off
- **THEN** the log entry about it does not contain the token

### Requirement: The secrets of a web view are not traced
In a traced message, the driver SHALL replace the password, the token and the header value
of the credentials of a web view, and the value of each of its cookies.

#### Scenario: Available entities with a web view
- **WHEN** the available entities with a web view that has a bearer token and a cookie are sent with message tracing on
- **THEN** the traced message has neither the token nor the value of the cookie

### Requirement: Values of a setup page are not traced
In a traced setup page the driver SHALL replace the value of each text, text area and password
field with `***`. The labels, ids and the other fields SHALL be traced as they are.

#### Scenario: A backup in a text area
- **WHEN** the setup flow shows a page with a text area that holds the configuration, while outgoing tracing is on
- **THEN** the logged value of the text area is `***`
