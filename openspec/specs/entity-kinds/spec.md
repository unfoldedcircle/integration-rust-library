# entity-kinds Specification

## Purpose

Gives a driver a typed way to define the entities of each entity type, report their attributes
and receive their commands, so that names and value ranges are checked by the compiler and the
library instead of on a Remote.

## Requirements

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

### Requirement: Remote and IR emitter definitions follow the Integration API
The definition of a remote entity SHALL be sent with the entity type `remote`, its features
with `send_cmd` always among them, and the options for simple commands, button mapping and user
interface the driver set. The definition of an IR emitter SHALL be sent with the entity type
`ir_emitter`, the feature `send_ir`, and the options for ports and IR formats the driver set.

#### Scenario: An emitter with two ports
- **WHEN** a driver defines an IR emitter with the ports "1" and "2"
- **THEN** a Remote receives the option `ports` with two entries that have an id and a name

### Requirement: A remote entity proposes its buttons and pages in typed form
A driver SHALL be able to define, for a remote entity, the commands of the physical buttons
of the Remote for a short and a long press, and pages with a grid of text buttons, icon
buttons, a number pad and a power switch, each page optionally with a background image. The
definition sent to a Remote SHALL have the `button_mapping` and `user_interface` options in
the format of the Integration API. The same structures SHALL be readable from JSON in that
format.

#### Scenario: A mapped button
- **WHEN** a driver maps the short press of the middle button to the simple command `CURSOR_ENTER`
- **THEN** a Remote that requests the available entities gets the button `DPAD_MIDDLE` with the command `CURSOR_ENTER` in the options of the entity

#### Scenario: Pages from a file
- **WHEN** a driver reads its pages from JSON in the format of the Integration API
- **THEN** it gets the same structure the builders produce and can set it on the entity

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

### Requirement: The layout of pages is checked
When a remote entity is added or redefined, the library SHALL refuse it with an error that
names the first problem if a page id is empty or used twice; if a grid is smaller than 1 x 1 or
larger than 8 x 12; if an item lies outside the grid of its page or overlaps another item; if a
text item has no text, an icon is not a Remote or custom icon, or a power switch is used
without the on-off feature; or if a background is not a custom image or is dimmed by more than
80 percent.

#### Scenario: An item outside the grid
- **WHEN** a driver adds a remote entity with an item in column 4 of a page that is 4 cells wide
- **THEN** adding fails with an error that names the page, the item and the size of the grid

#### Scenario: Overlapping items
- **WHEN** two items of a page cover the same cell
- **THEN** adding fails with an error that names both items

### Requirement: A refused definition changes nothing
A remote entity that is refused SHALL NOT be added, and a refused redefinition SHALL leave the
entity as it was.

#### Scenario: A refused redefinition
- **WHEN** a driver redefines a remote entity with pages that are refused
- **THEN** the redefinition fails and a Remote that requests the available entities gets the definition from before

### Requirement: A web view is defined in typed form
A driver SHALL be able to define a web view entity with its page and, optionally, its
credentials, certificate exception, cookies, zoom, background colour, user agent, navigation
controls, reload interval, device state API and button actions, without writing JSON. The
definition SHALL have the form the Integration API documents. A web view SHALL need no
handler code, and its state SHALL be reportable.

#### Scenario: A dashboard with a token
- **WHEN** a driver defines a web view for `https://dashboard.example.com/energy` with a bearer token, the desktop user agent and a zoom of 70
- **THEN** the options are `url`, `auth` with `type` `bearer` and the `token`, `user_agent` `desktop` and `zoom` 70

#### Scenario: The web server is down
- **WHEN** the driver reports the state unavailable for the web view
- **THEN** subscribed Remotes receive `entity_change` with state `UNAVAILABLE`

### Requirement: The page and the credentials of a web view are checked
When a web view is added or redefined, the driver SHALL be told of a page or of credentials
a Remote would refuse, with the option named: a page that is not an absolute `http` or
`https` URL, is longer than 2048 characters or contains a user name; credentials without
their required part, with a header that cannot be set, or with a value that is too long or
has characters that are not allowed.

#### Scenario: A password in the URL
- **WHEN** a driver adds a web view for `https://user:secret@host/`
- **THEN** adding fails with an error that names the option `url`, and the entity is not added

#### Scenario: A header that cannot be set
- **WHEN** a driver sets credentials with the header `Cookie`
- **THEN** adding fails with an error that names the option `auth.header_name`

### Requirement: The other options of a web view are checked
When a web view is added or redefined, the driver SHALL be told of these options a Remote
would refuse, with the option named: a certificate fingerprint that is not 64 hexadecimal
digits; more than 20 cookies or a cookie with an invalid name, value or path; a zoom outside
25 to 400; a background colour that is not `#RRGGBB`; a reload interval that is neither 0 nor
10 to 86400; a custom user agent that is empty, too long or not visible ASCII; an action
for a button with a fixed function.

#### Scenario: A zoom that is too small
- **WHEN** a driver sets a zoom of 10
- **THEN** adding fails with an error that names the option `zoom`

#### Scenario: A button with a fixed function
- **WHEN** a driver sets an action for the HOME button
- **THEN** adding fails with an error that names the button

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

### Requirement: Attributes that are not finite numbers are left out
An update SHALL leave out a numeric attribute whose value is not a finite number, and log a
warning, instead of sending `null`, which means "no value".

#### Scenario: A value that is NaN
- **WHEN** the driver updates the value of a number entity with NaN
- **THEN** no `entity_change` with that value is sent and a warning is logged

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

### Requirement: A button can report an unknown state
A driver SHALL be able to report the state of a button as unknown, one of the common entity
states.

#### Scenario: Unknown
- **WHEN** a driver reports a button as unknown
- **THEN** its state attribute is `UNKNOWN`

### Requirement: A sensor can carry a custom label
A driver SHALL be able to set the `custom_label` option of a sensor as a plain text.

#### Scenario: A label for the widget
- **WHEN** a driver defines a sensor with the custom label "Outside"
- **THEN** the definition has the option `custom_label: "Outside"`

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
