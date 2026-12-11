# Spec Delta

## Purpose

Gives a driver a typed way to define the entities of each entity type, report their attributes
and receive their commands, so that names and value ranges are checked by the compiler and the
library instead of on a Remote.

## ADDED Requirements

### Requirement: A typed definition produces the documented entity
For each of the kinds light, sensor, cover, climate, select and number, the definition a driver
builds SHALL be sent to a Remote with the entity type, feature names, device class and option
names of the Integration API. A kind with a default feature SHALL have it without the driver
naming it.

#### Scenario: A dimmable light
- **WHEN** a driver defines a light with the features on/off and dim
- **THEN** a Remote receives the entity type `light` with the features `on_off` and `dim`

### Requirement: A typed update produces the documented attributes
An update of a kind SHALL be sent with the attribute names and value formats of the
Integration API, and SHALL contain only the attributes the driver set.

#### Scenario: Brightness only
- **WHEN** a driver updates the brightness of a light to 128 and nothing else
- **THEN** the kept attributes change by `brightness: 128` only

#### Scenario: A sensor without a value
- **WHEN** a driver reports that a sensor has no value
- **THEN** the attribute `value` is sent as `null`

### Requirement: Commands arrive typed, with their parameters
The driver's handler SHALL receive a command of the kind with its parameters as typed values:
light on with optional brightness, hue, saturation and colour temperature, off and toggle; cover
open, close, stop and position; climate on, off, HVAC mode and target temperature; select
option, first, last, next and previous; number set value, increment and decrement.

#### Scenario: A light is turned on dimmed
- **WHEN** a Remote sends `on` with `brightness: 128` for a light
- **THEN** the handler receives the command "on" with brightness 128 and no colour

#### Scenario: A select option
- **WHEN** a Remote sends `select_option` with `option: "HDMI 2"` for a select entity
- **THEN** the handler receives the command to select the option `HDMI 2`

### Requirement: Invalid parameters do not reach the handler
A command with a parameter of the wrong type or outside the range of the Integration API,
or without a parameter the command requires, SHALL be answered with code 400 and a message
that names the parameter. An unknown command id SHALL be answered with code 501.

#### Scenario: Brightness out of range
- **WHEN** a Remote sends `on` with `brightness: 300` for a light
- **THEN** it receives `result` with code 400 naming `brightness`, and the handler is not called

#### Scenario: A position without a value
- **WHEN** a Remote sends `position` without the `position` parameter for a cover
- **THEN** it receives `result` with code 400

### Requirement: Entities without commands need no handler code
A driver SHALL be able to add an entity of a kind that has no commands, such as a sensor,
without writing a command handler. Any command for such an entity SHALL be answered with code
501.

#### Scenario: A sensor
- **WHEN** a driver adds a sensor without handler code and a Remote sends it a command
- **THEN** the Remote receives `result` with code 501
