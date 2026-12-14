# driver-setup Specification

## Purpose

Runs the setup conversation between a user at a Remote and the driver: the driver's code asks
questions and decides, the library carries the conversation over the Integration API.

## Requirements

### Requirement: A driver without a setup flow is set up at once
A driver that has no setup flow SHALL answer `setup_driver` with a `result` response with code
200 and then send `driver_setup_change` with event type `STOP` and state `OK`.

#### Scenario: Setup without a flow
- **WHEN** a Remote sends `setup_driver` to a driver without a setup flow
- **THEN** it receives `result` with code 200 followed by `driver_setup_change` with `STOP` and `OK`

### Requirement: A setup request starts the setup flow
When a Remote sends `setup_driver`, the driver SHALL answer with `result` code 200, send a
progress event (`driver_setup_change` with event type `SETUP` and state `SETUP`) and start the
setup flow. The flow SHALL be able to read whether the setup is a reconfiguration, the values of
the first page, and the language of the request or else the language the Remote reported.

#### Scenario: Starting a setup
- **WHEN** a Remote sends `setup_driver` with `reconfigure: true` and a value for `address`
- **THEN** the flow starts, sees the reconfiguration flag and the value, and the Remote receives `result` 200 and a progress event

### Requirement: The flow asks the user for input
When the flow asks for input with a form, the driver SHALL send `driver_setup_change` with
event type `SETUP`, state `WAIT_USER_ACTION` and the form as settings page. When the Remote
answers with `set_driver_user_data` and `input_values`, the driver SHALL answer with `result`
code 200 and give the values to the flow.

#### Scenario: A form
- **WHEN** the flow asks for input with a form that has a text field `address` and the user submits `10.0.0.5`
- **THEN** the Remote received the page with that field and the flow receives the value `10.0.0.5` for `address`

### Requirement: The flow asks the user for confirmation
When the flow asks for a confirmation, the driver SHALL send `driver_setup_change` with state
`WAIT_USER_ACTION` and the confirmation page. `set_driver_user_data` with `confirm: true` SHALL
let the flow continue; with `confirm: false` the question SHALL fail as aborted.

#### Scenario: The user confirms
- **WHEN** the flow asks for a confirmation and the Remote sends `confirm: true`
- **THEN** the flow continues

### Requirement: The flow asks again after invalid input
When the flow asks again with a message, the driver SHALL send the page with the error
`INVALID_INPUT` and the message as error message to a Remote that reported API version 0.19.0 or
newer. To other Remotes it SHALL send the page without an error and with the message as a text
at the top of the page.

#### Scenario: A wrong PIN on a current Remote
- **WHEN** the flow asks again with the message "Wrong PIN" and the Remote reported API 0.20.0
- **THEN** the Remote receives state `WAIT_USER_ACTION` with error `INVALID_INPUT`, the message and the page

#### Scenario: A wrong PIN on an older Remote
- **WHEN** the flow asks again with the message "Wrong PIN" and the Remote reported API 0.18.0
- **THEN** the Remote receives the page without an error, with "Wrong PIN" as its first field

### Requirement: The result of the flow ends the setup
When the flow returns success, the driver SHALL send `driver_setup_change` with `STOP` and
`OK`. When it returns an error, the driver SHALL send `STOP` and `ERROR` with the error's
code and message. The codes `INVALID_INPUT`, `ALREADY_CONFIGURED` and `NOT_SUPPORTED` SHALL be
sent as `OTHER` to a Remote that did not report API version 0.19.0 or newer.

#### Scenario: The device is not found
- **WHEN** the flow returns the not-found error with the message "No bridge found"
- **THEN** the Remote receives `STOP`, `ERROR`, error `NOT_FOUND` and the message

#### Scenario: A flow that panics
- **WHEN** the flow panics
- **THEN** the Remote receives `STOP` and `ERROR` with error `OTHER`, and a new setup can be started

### Requirement: The Remote is shown progress while the flow works
While a flow runs and is not waiting for the user, the driver SHALL send a progress event at
least every 10 seconds.

#### Scenario: A long discovery
- **WHEN** the flow works for 25 seconds before its next question
- **THEN** the Remote receives at least two progress events in that time

### Requirement: An aborted setup ends the flow
When the Remote sends `abort_driver_setup`, its connection ends, or it starts another setup,
the driver SHALL fail the flow's pending and later questions as aborted, send no further setup
events for that setup, and stop a flow that has not returned after 5 seconds.

#### Scenario: The user aborts while a page is shown
- **WHEN** the flow waits for input and the Remote sends `abort_driver_setup`
- **THEN** the question fails as aborted and no `driver_setup_change` is sent for the flow's result

### Requirement: One setup runs at a time
While a setup of one Remote runs, the driver SHALL answer `setup_driver` of another Remote
with `result` code 503. `setup_driver` from the Remote whose setup runs SHALL abort that setup
and start a new one. The flow of a new setup SHALL start only after the flow of the setup
before it has returned or was stopped; the Remote SHALL receive the answer to `setup_driver`
and the progress at once.

#### Scenario: A second Remote starts a setup
- **WHEN** a setup of one Remote is waiting for input and another Remote sends `setup_driver`
- **THEN** the second Remote receives `result` with code 503 and the first setup continues

#### Scenario: A setup started over while the old flow ends
- **WHEN** a Remote aborts a setup whose flow keeps working, and sends `setup_driver` again
- **THEN** the new flow starts after the old flow returned, and never while it runs

### Requirement: Unexpected user data is rejected
The driver SHALL answer `set_driver_user_data` with `result` code 400 when no setup of that
Remote is waiting for it, or when the data is not of the kind that was asked for.

#### Scenario: Data without a question
- **WHEN** a Remote sends `set_driver_user_data` while no setup is waiting
- **THEN** it receives `result` with code 400

### Requirement: Messages of the library are translated
The messages the library itself shows in a setup SHALL come from its catalog of
translations, in every language the catalog has: that a value of a page is missing or not
valid, with the id of the field, and that the setup flow failed unexpectedly.

#### Scenario: A flow panics
- **WHEN** a setup flow panics and the user has a German Remote
- **THEN** the error of the setup has a German message

### Requirement: A flow can wait for the abort of its setup
A setup flow SHALL be able to wait for the moment its setup is aborted, and to check whether
it is aborted, while it waits for something that is not an answer of the user, also while
its context is lent to another call.

#### Scenario: The user aborts during a search
- **WHEN** a flow searches the network and the user aborts the setup
- **THEN** the flow learns it at once and not at its next question

#### Scenario: The user aborts while the context is lent
- **WHEN** a flow lends its context to a pairing call and the user aborts the setup
- **THEN** the flow learns it at once through the abort signal it took before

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

### Requirement: A flow reaches the running driver
A setup flow SHALL be able to act on the running driver as other tasks of the driver do:
add and remove devices and entities, and set the device state.

#### Scenario: Entities after pairing
- **WHEN** a setup flow pairs a device and adds its entity before it returns
- **THEN** the Remote that set up the driver finds the entity among the available entities

### Requirement: A setup page is sent even with values it cannot carry
A setup page SHALL be sent even when a value of the flow cannot be carried, and the driver SHALL
log a warning for each such value: a number of a number field that is not finite is left out,
its value then being 0, or the nearest limit when 0 is outside the range; a whole number beyond
the 32-bit range is limited to it; an image of a confirmation page over 32768 characters is
left out.

#### Scenario: An image that is too large
- **WHEN** a flow asks for confirmation with an image of 40000 characters
- **THEN** the page is sent without the image and a warning is logged

#### Scenario: A value that is not finite, with 0 out of the range
- **WHEN** a flow asks for a number from 5 to 10 with a value that is not finite
- **THEN** the field is sent with the value 5

### Requirement: A question the flow gave up does not answer the next one
When a flow gives up a question, for example with a timeout, and asks the next one, it SHALL
receive the answer to the next question. A late answer to the question it gave up SHALL be
dropped if it reaches the driver before the next page is sent; after that, an answer of the
other kind of page SHALL be refused, and one of the same kind SHALL count for the next page,
because the answer does not name its page.

#### Scenario: A confirmation with a timeout
- **WHEN** a flow gives up a confirmation after a timeout and asks for a name, and the Remote then answers the confirmation and the name
- **THEN** the flow receives the name

#### Scenario: Two forms
- **WHEN** a flow gives up a form and asks with another form, and the answer to the first form reaches the driver after the second form was sent
- **THEN** the flow receives that answer as the answer to the second form

### Requirement: An older Remote gets the next page after a pause
For a Remote that reports neither core 0.88.2 or newer nor firmware 2.15.0 or newer, the
library SHALL send a setup page, and the result of the setup, no sooner than 100 ms after the
user's last answer, also an answer to a page the flow gave up, or after the start of the
setup. A suffix of a version such as `-bt` SHALL be ignored, and a Remote that reports no
version SHALL count as older. A newer Remote SHALL get the page at once.

#### Scenario: An older Remote
- **WHEN** a Remote with core `0.88.1-bt` and firmware `2.14.3` answers a page and the flow asks the next question at once
- **THEN** the next page is sent 100 ms after the answer

#### Scenario: The result
- **WHEN** a Remote with core `0.88.1-bt` and firmware `2.14.3` answers the last page and the flow returns at once
- **THEN** the result of the setup is sent 100 ms after the answer

#### Scenario: An answer to a page given up
- **WHEN** an older Remote answers a page the flow gave up, and the flow asks the next question at once
- **THEN** the next page is sent 100 ms after the flow found that answer

#### Scenario: A newer core
- **WHEN** a Remote with core `0.88.2-bt` answers a page and the flow asks the next question at once
- **THEN** the next page is sent at once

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
