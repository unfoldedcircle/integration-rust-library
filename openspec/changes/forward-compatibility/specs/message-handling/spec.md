## ADDED Requirements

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
