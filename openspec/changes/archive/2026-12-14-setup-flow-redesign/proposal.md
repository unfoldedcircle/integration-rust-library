# Proposal

## Why

The standard setup flow (`DeviceSetupFlow` with the `DeviceSetup` trait) cannot be released as
it is:

- It is hard to tell which pages the library shows and which the driver shows. Every hook
  (`discover`, `pair`, `reconfigure`) gets the whole setup context and may show any page, so
  drivers will put their own setup steps inside them.
- A driver cannot add a single page, such as settings after pairing or a field on the choice
  page, without writing the whole setup again as its own flow.
- Settings are a conversation the driver writes by hand: a loop with `ask_again` and the abort
  handling, for every driver.

The setups of the existing drivers (Apple TV, Hue, Denon/Marantz, Home Assistant, Roon and
others) follow one outline with a few extension points. Two live tests on a Remote and its web
configurator showed that the Remote already supports what a better flow needs:

- A waiting page can be replaced by the next page or the result without the user selecting
  *Next*.
- A confirmation page can be shown again with an error.

## What Changes

- **BREAKING** The `DeviceSetup` trait is replaced. A driver implements:
  - `discover(&Search)`: finds devices, without access to pages;
  - `pair(&mut SetupUi, found)`: a conversation that may show pages;
  - optionally `SETTINGS_PAGES`, `settings_form` and `apply_settings` for one or more declared
    settings pages, after pairing and from the menu;
  - optionally `menu_actions` and `action` for its own entries in the menu.

  `ASKS_ADDRESS`, `RECONFIGURES` and `reconfigure` are removed.
- **New `DeviceSetupFlow` options**, all data:
  - `search_field`, `without_search_page` (replaces `ASKS_ADDRESS = false`);
  - `choice_field`, `select_many`, `single_device`;
  - `with_texts` and `with_log_level` stay.
- **New `SetupUi`**: the view of the setup in a conversation. It has:
  - `ask`, `ask_again(message)` (the last form again), `confirm`;
  - `wait_for(page, work)`: shows a page while the work runs and moves on by itself;
  - `answers`, `discovery`, `language`, `text`, `format`.
- **The standard flow becomes a state machine of named steps** that the library owns, on the
  `rust-fsm` crate. The page ids and the log name every step.
- **Behaviour changes of the standard flow:**
  - Nothing found, or an address the driver rejects, shows the search page again with a message
    instead of failing the setup.
  - The menu offers *Configure* when the driver has settings pages.
  - The menu offers the driver's own actions.
  - The menu shows only the actions, with *Configure* selected, or *Add* without a device to
    configure. An action for a device asks for the device on a page of its own, which is skipped
    when there is one device.
  - With `single_device`, the menu has no *Add* and no *Remove*.
- **Enhanced options:** `with_expert_options` adds a checkbox `expert` to the first page and the
  menu; the chosen action still runs, and the driver shows more where it learns the choice
  (`SettingsContext`, `SetupUi::expert`, `Search::expert`). The log level becomes the last menu
  action instead of replacing the chosen action.
- **No setup timeout by default:** the UI of the Remote has its own, which depends on the power
  supply. A driver can still set one.
- **A dropdown is sent with an item selected:** the selected one or the first, so every UI shows
  a selection.
- **Free-form flows** (`SetupFlow`, `SetupContext`) stay. They gain:
  - `SetupContext::wait_for`;
  - a confirmation page with an error: `Confirmation::error`;
  - `Form::id` and `Confirmation::id` to name a page in the log.
- ADR 0006 is changed in place (allowed before the first release): the standard flow is a state
  machine of named steps; an own flow stays one asynchronous function.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-setup`:
  - nothing found shows the search page again;
  - the menu offers *Configure* for settings pages and the driver's own actions;
  - the menu has the actions only; an action for a device asks for the device on its own page;
  - the log level is a menu action instead of an expert checkbox; a driver can offer enhanced
    options;
  - new requirements for settings pages, extra fields, a single device, several devices at
    once, and abort during settings.
- `driver-setup`:
  - a page shown while the flow works moves on by itself;
  - a confirmation page can be shown again with an error;
  - a dropdown is sent with an item selected;
  - a setup has no timeout unless one is set.

## Impact

- **Integration API:** `driver_setup_change` and `set_driver_user_data`, as today. Both new page
  behaviours worked in the live tests with Remotes of API 0.20, and both follow from the core
  sources: a new page or a result replaces a page that waits, and `INVALID_INPUT` is shown on a
  repeated confirmation.
  - **A Remote below API 0.19** gets a confirmation error as text at the top of the page, as it
    gets a form error today.
  - **Spec text:** that both behaviours are allowed is proposed separately for the Integration
    API (enhancements E1 and E2). This change does not depend on it.
- **New dependency:** `rust-fsm` 0.8, MIT, with `default-features = false, features = ["std"]`.
  The maintainer approved it for this change. It is not behind a feature flag, because the
  standard flow is always built.
- **Code:** `src/setup/` (a new `devices/` module with the frame, the runner, `SetupUi`,
  `Search`, `MenuAction`), `src/engine/core.rs` (an error on a confirmation), the example
  `devices`, `tests/device_setup.rs`, `docs/porting.md`, `CHANGELOG.md`.
- **Drivers on the old trait** must be ported. None is released.
