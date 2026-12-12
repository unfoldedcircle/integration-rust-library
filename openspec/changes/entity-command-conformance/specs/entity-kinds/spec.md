## MODIFIED Requirements

### Requirement: Remote entity commands arrive typed
The handler of a remote entity SHALL receive on, off and toggle, a single command with its
name, repeat count, delay and hold time, and a command sequence with its names and the same
timing values. A send command without a command name, or a sequence without names, SHALL be
answered with code 400.

#### Scenario: A repeated command
- **WHEN** a Remote sends `send_cmd` with `command: "VOLUME_UP"`, `repeat: 3` and `delay: 100` for a remote entity
- **THEN** the handler receives the command `VOLUME_UP` with repeat 3, delay 100 milliseconds and hold 0

#### Scenario: A sequence
- **WHEN** a Remote sends `send_cmd_sequence` with `sequence: ["1", "2", "ENTER"]`
- **THEN** the handler receives the three names in order with repeat 1 and no delay

### Requirement: The commands of buttons and pages are checked
When a remote entity is added or redefined, the library SHALL refuse it with an error that
names the first problem if a simple command is empty, longer than 20 characters, contains
whitespace or has the name of a command of the entity itself; if a button is mapped twice or
to no command; or if a button or an item uses a command the entity does not have or a send
command with an invalid name or a timing value that the command parser would refuse.

#### Scenario: A command the entity does not have
- **WHEN** a driver adds a remote entity with a button that sends `GUIDE`, which is not among its simple commands
- **THEN** adding fails with an error that names the button and the command

#### Scenario: A power command without the feature
- **WHEN** a driver maps a button to `toggle` on a remote entity without the toggle feature
- **THEN** adding fails with an error that names the missing feature

#### Scenario: A command sent by name
- **WHEN** a driver maps a button to a send command with the name `GUIDE`, which is not among the simple commands
- **THEN** the entity is accepted

#### Scenario: The same limits as the commands
- **WHEN** a driver maps a button to a send command with repeat 0, and another with repeat 1001
- **THEN** the first is accepted and the second refused, as a Remote's command would be

## ADDED Requirements

### Requirement: Timing values of remote commands have defaults and limits
A repeat count that is missing or 0 SHALL be 1, and a hold time that is missing SHALL be 0. A
delay that is missing SHALL reach the handler as not given, so that the driver chooses one. A
repeat count over 1000, or a delay or hold time over 60000 milliseconds, SHALL be answered with
code 400.

#### Scenario: Repeat 0
- **WHEN** a Remote sends `send_cmd` with `repeat: 0`
- **THEN** the handler receives the command with repeat 1

#### Scenario: No delay
- **WHEN** a Remote sends `send_cmd` without `delay`
- **THEN** the handler receives the command without a delay and picks one for the device
