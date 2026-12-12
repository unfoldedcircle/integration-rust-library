## MODIFIED Requirements

### Requirement: Commands arrive typed, with their parameters
The driver's handler SHALL receive a command of the kind with its parameters as typed values:
light on with optional brightness, hue, saturation and colour temperature, off and toggle; cover
open, close, stop and position; climate on, off, HVAC mode with an optional target temperature
and target temperature; select option, first, last, next and previous; number set value,
increment and decrement.

#### Scenario: A light is turned on dimmed
- **WHEN** a Remote sends `on` with `brightness: 128` for a light
- **THEN** the handler receives the command "on" with brightness 128 and no colour

#### Scenario: A select option
- **WHEN** a Remote sends `select_option` with `option: "HDMI 2"` for a select entity
- **THEN** the handler receives the command to select the option `HDMI 2`

#### Scenario: Heating to a temperature
- **WHEN** a Remote sends `hvac_mode` with `hvac_mode: "HEAT"` and `temperature: 23` for a climate entity
- **THEN** the handler receives the HVAC mode heat with the target temperature 23

### Requirement: Timing values of remote commands have defaults and limits
A repeat count that is missing or 0 SHALL be 1, and a hold time that is missing SHALL be 0. A
delay that is missing SHALL reach the handler as not given, so that the driver chooses one. A
repeat count over 100, or a delay or hold time over 10000 milliseconds, the limits of the remote
entity documentation, SHALL be taken as the limit, with a warning.

#### Scenario: Repeat 0
- **WHEN** a Remote sends `send_cmd` with `repeat: 0`
- **THEN** the handler receives the command with repeat 1

#### Scenario: No delay
- **WHEN** a Remote sends `send_cmd` without `delay`
- **THEN** the handler receives the command without a delay and picks one for the device

#### Scenario: Over the limit
- **WHEN** a Remote sends `send_cmd` with `repeat: 500`
- **THEN** the handler receives the command with repeat 100

### Requirement: The commands of buttons and pages are checked
When a remote entity is added or redefined, the library SHALL refuse it with an error that
names the first problem if a simple command is empty, longer than 20 characters, contains
whitespace or has the name of a command of the entity itself; if a button is mapped twice or
to no command; or if a button or an item uses a command the entity does not have or a send
command with an invalid name or a timing value outside the limits of the remote entity
documentation.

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
- **WHEN** a driver maps a button to a send command with repeat 0, and another with repeat 101
- **THEN** the first is accepted and the second refused, as a Remote would not store it

## ADDED Requirements

### Requirement: A sensor can carry a custom label
A driver SHALL be able to set the `custom_label` option of a sensor as a plain text.

#### Scenario: A label for the widget
- **WHEN** a driver defines a sensor with the custom label "Outside"
- **THEN** the definition has the option `custom_label: "Outside"`
