## ADDED Requirements

### Requirement: A remote entity can have press-and-hold
A remote entity with press-and-hold SHALL have the feature `stop_send`. A held button SHALL reach
its handler as one `Hold` at the first `send_cmd` with `press: true`, with the following requests
answered without reaching it, and one `Release` with the reason `Released` at `stop_send`. A
`stop_send` while nothing is held SHALL reach it as a `Stop`.

#### Scenario: A held volume key
- **WHEN** a Remote sends `send_cmd` `VOLUME_UP`, then four times with `press: true`, then `stop_send`
- **THEN** the handler gets a send, a `Hold` and a `Release` of `VOLUME_UP`, and every request is answered `OK`

#### Scenario: A stop with nothing held
- **WHEN** a Remote sends `stop_send` and no button is held
- **THEN** the handler gets a `Stop` without a command

### Requirement: A hold ends by its stop conditions
A hold SHALL end with a `Release` and its reason when no request of the button came for 300 ms,
when the holding Remote disconnects or goes to standby, when another command arrives for an
entity of the same device, when the entity is removed, and when the driver stops.

#### Scenario: A lost release
- **WHEN** a Remote sends `send_cmd` with `press: true` and nothing for 300 ms
- **THEN** the handler gets a `Release` with the reason `KeepAliveTimeout`

#### Scenario: The Remote disconnects
- **WHEN** the Remote that holds a button disconnects
- **THEN** the handler gets a `Release` with the reason `RemoteGone`

### Requirement: A hold keeps the order of the commands of its device
No other command of the device SHALL run between a `Hold` and its `Release`. Every `Hold` the
handler got SHALL be followed by exactly one `Release`, also when it failed. A `Hold` whose hold
ended while it waited SHALL NOT reach the handler, and no `Release` SHALL follow.

#### Scenario: Another command during a hold
- **WHEN** a command for another entity of the device arrives while a button is held
- **THEN** the handler gets the `Release` with the reason `Replaced` before that command runs

#### Scenario: Released while waiting
- **WHEN** the hold ends while its `Hold` waits behind other commands of the device
- **THEN** the `Hold` is answered `OK` and reaches neither handler nor device, and no `Release` follows
