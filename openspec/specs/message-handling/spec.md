# message-handling Specification

## Purpose

Validates the Integration API messages a Remote sends and makes sure every request gets an answer,
so that a faulty or newer Remote degrades to error responses instead of a broken connection.

## Requirements

### Requirement: Every request is answered
The driver SHALL answer every request of an authenticated Remote with exactly one response that
carries the request's `id` as `req_id`. The exception the Integration API defines is
`get_device_state`, which is answered with a `device_state` event.

#### Scenario: A supported request
- **WHEN** a Remote sends `get_driver_version` with id 7
- **THEN** it receives one response with `req_id` 7

### Requirement: Unsupported requests get an error response
The driver SHALL answer a request whose message name it does not know or does not support with
a `result` response with code 501 and an error object with code `NOT_IMPLEMENTED`. The connection
SHALL stay open.

#### Scenario: An unknown request
- **WHEN** a Remote sends a request with the message name `make_coffee`
- **THEN** it receives a `result` response with code 501 and the connection stays usable

### Requirement: Malformed messages get an error response
The driver SHALL answer a text message that is not valid JSON, has no valid `kind`, or lacks a
field its kind requires, with a `result` response with code 400 and an error object with code
`BAD_REQUEST`. The `req_id` SHALL be the message's `id` when it can be read, otherwise 0.

#### Scenario: Not JSON
- **WHEN** a Remote sends the text `not json`
- **THEN** it receives a `result` response with code 400 and `req_id` 0

#### Scenario: A request without a message name
- **WHEN** a Remote sends `{"kind":"req","id":5}`
- **THEN** it receives a `result` response with code 400 and `req_id` 5

### Requirement: Repeated malformed messages end the connection
The driver SHALL close a connection with WebSocket close code 1008 after 10 malformed messages
in a row. A well-formed message SHALL reset the count, a text message and a voice frame alike.

#### Scenario: A Remote sends only garbage
- **WHEN** a Remote sends 10 malformed messages one after the other
- **THEN** the driver closes the connection with code 1008

#### Scenario: Garbage around a voice frame
- **WHEN** a Remote sends 9 malformed messages, a voice frame and 9 malformed messages
- **THEN** the connection stays open

### Requirement: Unknown events and responses are ignored
The driver SHALL ignore an event whose message name it does not know and a response whose
`req_id` matches no request it sent. Neither SHALL be answered nor end the connection.

#### Scenario: An event of a newer Remote
- **WHEN** a Remote sends an event with a message name the driver does not know
- **THEN** nothing is sent back and the connection stays usable

### Requirement: What a newer Remote adds does not break a message
The driver SHALL ignore fields of a text message it does not read, such as `cat` and `ts`,
whatever their value, and fields of `set_driver_user_data` other than `input_values` and
`confirm`. It SHALL take `entity_ids: null` as no ids.

#### Scenario: An unknown event category
- **WHEN** a Remote sends `exit_standby` with a `cat` the driver does not know
- **THEN** the driver handles the event

#### Scenario: A setup answer with an extra field
- **WHEN** a Remote answers an input page with `input_values` and a field the driver does not know
- **THEN** the flow receives the input values

#### Scenario: No entity ids
- **WHEN** a Remote sends `subscribe_events` with `entity_ids: null`
- **THEN** it is answered with code 200 and subscribed to all entities

### Requirement: Binary messages of a newer Remote are ignored
The driver SHALL ignore a binary frame that is a protobuf message without a message it knows.
A binary frame that is not a protobuf message SHALL count as malformed and SHALL NOT be answered.

#### Scenario: A new binary message
- **WHEN** a Remote sends a binary message the driver does not know
- **THEN** nothing is sent back and it does not count as malformed

#### Scenario: Binary garbage
- **WHEN** a Remote sends a binary frame that is not protobuf
- **THEN** nothing is sent back and it counts as malformed
