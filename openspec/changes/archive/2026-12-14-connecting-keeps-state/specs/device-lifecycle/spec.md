## MODIFIED Requirements

### Requirement: Entities of a device that cannot be used are unavailable
While the connection of a device is unreachable, or connecting after it was unreachable, the
driver SHALL report the state `UNAVAILABLE` for each of its entities, in `entity_change` events
and in `entity_states`. It SHALL keep the attributes the driver reports meanwhile. Connecting
after the device was connected or disconnected SHALL keep the states of its entities.

#### Scenario: A device becomes unreachable
- **WHEN** the driver sets a device to unreachable and a Remote subscribed to one of its entities
- **THEN** the Remote receives `entity_change` with state `UNAVAILABLE` for that entity

#### Scenario: Entity states of an unreachable device
- **WHEN** a Remote requests the entity states while a device is unreachable
- **THEN** its subscribed entities are reported with state `UNAVAILABLE`

#### Scenario: A device that connects at once
- **WHEN** a Remote subscribes to an entity with the state `OFF` of a disconnected device, and the driver sets the device to connecting and then to connected
- **THEN** the Remote receives `entity_change` with `OFF` once, and no `UNAVAILABLE`

#### Scenario: Connecting after a failed attempt
- **WHEN** a device was unreachable and the driver sets it to connecting
- **THEN** its entities stay `UNAVAILABLE` and no `entity_change` is sent

### Requirement: Entities show their state again when the device is back
When the connection of a device changes from a connection that makes its entities unavailable
to connected or disconnected, the driver SHALL send `entity_change` for each of its entities with
the kept state, or `UNKNOWN` if the entity has none. A device that is disconnected SHALL NOT make
its entities unavailable.

#### Scenario: The device reconnects
- **WHEN** an entity was `ON`, its device became unreachable, the driver reported `OFF` meanwhile and then sets the device to connected
- **THEN** a subscribed Remote receives `entity_change` with state `OFF`

#### Scenario: A device disconnected on purpose
- **WHEN** the driver sets a connected device to disconnected
- **THEN** no `entity_change` is sent for its entities
