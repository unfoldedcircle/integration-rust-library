## ADDED Requirements

### Requirement: A configured device that needs the user is marked
A driver SHALL be able to give a reason why a configured device needs the user. The device page
SHALL list such a device with a mark and the reason, in each language of the reason, and SHALL
preselect the first marked device for an own action for a device.

#### Scenario: A TV that has to be paired again
- **WHEN** the driver gives TV 2 the reason "Pair again" and the user chooses the own action "pair again" for a device
- **THEN** the device page lists `! TV 2 (2): Pair again` and has TV 2 selected

#### Scenario: Removing a device
- **WHEN** a device is marked and the user chooses `remove`
- **THEN** the device page shows the mark and has the first device selected
