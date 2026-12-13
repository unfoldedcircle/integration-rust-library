## MODIFIED Requirements

### Requirement: IR emitter commands arrive typed
The handler of an IR emitter SHALL receive the command to send a code with the code, its
format (`PRONTO` if none is given), the output port if one is given, and the repeat count, and
the command to stop sending with the port if one is given. A repeat count that is missing or 0
SHALL be 1, and one over 100 SHALL be 100, with a warning, as for a remote entity. A send command without a code SHALL
be answered with code 400.

#### Scenario: Sending a code
- **WHEN** a Remote sends `send_ir` with a code and `port: "2"` for an IR emitter
- **THEN** the handler receives the code with the format `PRONTO`, the port `2` and repeat 1

#### Scenario: Repeat 0 and over the limit
- **WHEN** a Remote sends `send_ir` with `repeat: 0`, and then with `repeat: 5000`
- **THEN** the handler receives repeat 1, and then repeat 100

### Requirement: Timing values of remote commands have defaults and limits
A repeat count that is missing or 0 SHALL be 1, and a hold time that is missing SHALL be 0. A
delay that is missing SHALL reach the handler as not given, so that the driver chooses one. A
repeat count over 100, or a delay or hold time over 10000 milliseconds, the limits of the remote
entity documentation, SHALL be taken as the limit with a warning, however large the value.

#### Scenario: Repeat 0
- **WHEN** a Remote sends `send_cmd` with `repeat: 0`
- **THEN** the handler receives the command with repeat 1

#### Scenario: No delay
- **WHEN** a Remote sends `send_cmd` without `delay`
- **THEN** the handler receives the command without a delay and picks one for the device

#### Scenario: Over the limit
- **WHEN** a Remote sends `send_cmd` with `repeat: 500`
- **THEN** the handler receives the command with repeat 100

#### Scenario: Far over the limit
- **WHEN** a Remote sends `send_cmd` with a delay of `1e15`
- **THEN** the handler receives the command with a delay of 10000 milliseconds
