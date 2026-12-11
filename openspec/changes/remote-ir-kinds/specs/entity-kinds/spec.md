# Spec Delta

## Purpose

Gives a driver a typed way to define the entities of each entity type, report their attributes
and receive their commands, so that names and value ranges are checked by the compiler and the
library instead of on a Remote.

## ADDED Requirements

### Requirement: Remote entity commands arrive typed
The handler of a remote entity SHALL receive on, off and toggle, a single command with its
name, repeat count, delay and hold time, and a command sequence with its names and the same
timing values. A repeat count that is missing SHALL be 1, and a delay or hold time that is
missing SHALL be 0. A send command without a command name, or a sequence without names,
SHALL be answered with code 400.

#### Scenario: A repeated command
- **WHEN** a Remote sends `send_cmd` with `command: "VOLUME_UP"`, `repeat: 3` and `delay: 100` for a remote entity
- **THEN** the handler receives the command `VOLUME_UP` with repeat 3, delay 100 milliseconds and hold 0

#### Scenario: A sequence
- **WHEN** a Remote sends `send_cmd_sequence` with `sequence: ["1", "2", "ENTER"]`
- **THEN** the handler receives the three names in order with repeat 1

### Requirement: IR emitter commands arrive typed
The handler of an IR emitter SHALL receive the command to send a code with the code, its
format (`PRONTO` if none is given), the output port if one is given, and the repeat count (1 if
none is given), and the command to stop sending with the port if one is given. A send command
without a code SHALL be answered with code 400.

#### Scenario: Sending a code
- **WHEN** a Remote sends `send_ir` with a code and `port: "2"` for an IR emitter
- **THEN** the handler receives the code with the format `PRONTO`, the port `2` and repeat 1

### Requirement: Remote and IR emitter definitions follow the Integration API
The definition of a remote entity SHALL be sent with the entity type `remote`, its features
with `send_cmd` always among them, and the options for simple commands, button mapping and user
interface the driver set. The definition of an IR emitter SHALL be sent with the entity type
`ir_emitter`, the feature `send_ir`, and the options for ports and IR formats the driver set.

#### Scenario: An emitter with two ports
- **WHEN** a driver defines an IR emitter with the ports "1" and "2"
- **THEN** a Remote receives the option `ports` with two entries that have an id and a name
