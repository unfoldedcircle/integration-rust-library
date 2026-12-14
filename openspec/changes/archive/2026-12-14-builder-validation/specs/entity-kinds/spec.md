## MODIFIED Requirements

### Requirement: The commands of buttons and pages are checked
When a remote entity is added or redefined, the library SHALL refuse it with an error that
names the first problem if a simple command is empty, longer than 60 characters, contains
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

### Requirement: Definitions follow the documented option rules
Adding or redefining an entity SHALL fail with an error that names the option when an option
breaks a rule of the entity documentation: light colour temperature steps and media player
volume steps from 2 to 100, number and sensor decimals from 0 to 6, a number step of at least
0.000001, a climate target temperature step of at least 0.1, media player simple command names
of up to 60 uppercase letters, digits and `/_.:+#*°@%()?-`, and numbers that are not finite.

#### Scenario: Too few colour temperature steps
- **WHEN** the driver adds a light with one colour temperature step
- **THEN** adding fails with an error that names `color_temperature_steps`

#### Scenario: A limit that is not a number
- **WHEN** the driver adds a number entity whose minimum is NaN
- **THEN** adding fails with an error that names `min`

## ADDED Requirements

### Requirement: Long simple command names are taken with a warning
A simple command name of 21 to 60 characters, longer than the Integration API states, SHALL be
taken, and adding the entity SHALL log one warning that counts such names and names the first.
Drivers use such names and the Remote keeps them, so users have them in activities and pages.

#### Scenario: A receiver with long command names
- **WHEN** a driver adds a remote entity with the simple command `EFFECT_SPEAKER_SELECTION_SURROUND_BACK_FRONT_HEIGHT`
- **THEN** the entity is added and a warning is logged

### Requirement: IR emitter ports follow the API
Adding or redefining an IR emitter SHALL fail with an error when a port has an id that is empty
or longer than 32 characters, or a name that is empty or longer than 50 characters.

#### Scenario: A port without a name
- **WHEN** a driver adds an IR emitter with a port whose name is empty
- **THEN** adding fails with an error that names the port name

### Requirement: Voice assistant options follow the API
Adding or redefining a voice assistant SHALL fail with an error when its audio has a number of
channels other than 1 or 2, or a sample rate other than 8000, 11025, 16000, 22050, 24000, 44100
or 48000, or when a profile has a name that is empty or longer than 50 characters.

#### Scenario: Three channels
- **WHEN** a driver adds a voice assistant with audio of 3 channels
- **THEN** adding fails with an error that names the channels
