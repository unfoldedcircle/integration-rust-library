# Spec Delta

## ADDED Requirements

### Requirement: A flow reaches the running driver
A setup flow SHALL be able to act on the running driver as other tasks of the driver do:
add and remove devices and entities, and set the device state.

#### Scenario: Entities after pairing
- **WHEN** a setup flow pairs a device and adds its entity before it returns
- **THEN** the Remote that set up the driver finds the entity among the available entities
