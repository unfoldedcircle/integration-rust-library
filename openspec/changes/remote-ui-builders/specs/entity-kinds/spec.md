# Spec Delta

## ADDED Requirements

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
names the first problem if a simple command is empty, longer than 20 characters, contains
whitespace or has the name of a command of the entity itself; if a button is mapped twice or
to no command; or if a button or an item uses a command the entity does not have or a send
command with an invalid name or timing value.

#### Scenario: A command the entity does not have
- **WHEN** a driver adds a remote entity with a button that sends `GUIDE`, which is not among its simple commands
- **THEN** adding fails with an error that names the button and the command

#### Scenario: A power command without the feature
- **WHEN** a driver maps a button to `toggle` on a remote entity without the toggle feature
- **THEN** adding fails with an error that names the missing feature

#### Scenario: A command sent by name
- **WHEN** a driver maps a button to a send command with the name `GUIDE`, which is not among the simple commands
- **THEN** the entity is accepted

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
