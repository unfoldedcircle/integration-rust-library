## MODIFIED Requirements

### Requirement: A setup ends after a timeout
The driver SHALL end a setup that has not ended within the setup timeout, if the driver or the
environment sets one; by default there SHALL be no timeout, since the UI of the Remote has its
own. It SHALL send the Remote state `ERROR` with error `TIMEOUT` and end the flow as on an
abort. A timeout of zero SHALL mean no timeout.

#### Scenario: The user walks away
- **WHEN** a setup timeout is set and a setup waits for input longer than it
- **THEN** the Remote receives `driver_setup_change` with state `ERROR` and error `TIMEOUT`, and the flow's question fails as aborted

#### Scenario: No timeout
- **WHEN** neither the driver nor the environment sets a setup timeout, or it is zero
- **THEN** a setup is never ended by the driver for its duration

## ADDED Requirements

### Requirement: A page shown while the flow works moves on by itself
A flow SHALL be able to show a confirmation page while it works, such as while a device waits
for its button to be pressed. When the work is done, the driver SHALL send the next page or the
result without waiting for the user. A confirmation of the page while the work runs SHALL be
answered with `result` code 200, and the flow SHALL go on when the work is done.

#### Scenario: A link button
- **WHEN** a flow shows a page while it waits for a button, and the button is pressed after 5 s
- **THEN** the Remote receives the next page after 5 s without having sent `set_driver_user_data`

#### Scenario: The user selects Next too early
- **WHEN** the Remote confirms the page while the work runs
- **THEN** it receives `result` with code 200, and the next page when the work is done

#### Scenario: Abort while waiting
- **WHEN** the setup is aborted while the work runs
- **THEN** the work is stopped and the flow ends as aborted

### Requirement: A confirmation page can be shown again with an error
When the flow shows a confirmation page again with a message, the driver SHALL send the page
with the error `INVALID_INPUT` and the message as error message to a Remote that reported API
version 0.19.0 or newer. To other Remotes it SHALL send the page without an error and with the
message at the top of its text.

#### Scenario: The button was not pressed
- **WHEN** the flow shows the confirmation "Link the hub" again with the message "Button not pressed" and the Remote reported API 0.20.0
- **THEN** the Remote receives state `WAIT_USER_ACTION`, error `INVALID_INPUT`, the message and the same page

#### Scenario: An older Remote
- **WHEN** the same happens and the Remote reported API 0.18.0
- **THEN** the Remote receives the page without an error, with "Button not pressed" at the top of its text

### Requirement: A dropdown has an item selected
A dropdown on a setup page SHALL be sent with an item selected: the one the flow selected, or
the first item. A dropdown without items SHALL be sent without a value.

#### Scenario: No item selected by the flow
- **WHEN** a flow shows a dropdown with two items and selects none
- **THEN** the page is sent with the first item as the value of the dropdown
