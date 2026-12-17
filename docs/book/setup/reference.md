# Reference

## `DeviceSetupFlow`

`DeviceSetupFlow::new(setup, devices)` makes the flow from the driver's `DeviceSetup` and the `config::DeviceStore`
that keeps the devices. Give it to `IntegrationBuilder::setup`. The options:

| Option | What it does |
|---|---|
| `without_address_entry()` | The advanced setup offers no address: for a driver that can't look a device up by its address. |
| `choice_field(field)` | Adds a field to the choice page, below the choice. Its value is in `SetupUi::answers` while the driver pairs. With such a field, the choice page is also shown for the one device at an entered address. |
| `select_many()` | A checkbox per found device, with the id `choice.<device id>`. The chosen devices are paired and configured in turn and stored in one write; if one fails, none is stored. None ticked shows the page again. No effect with `single_device`. |
| `single_device()` | One device: no device page, and the menu has no `add` and no `remove`. `configure` and the own actions for a device get the stored device; a first setup, `reset` and a device returned by an own action without a device replace it. A backup with more than one device is refused. |
| `with_log_level(log)` | Feature `logging`. The menu of an advanced later setup gets the action `log_level`, the last one, for a page where the user overrides the log level or sets it back (`logging::LogHandle::override_field`), with debug and trace for the driver only when the handle has `with_driver_targets`. |
| `with_texts(&catalog)` | Takes the texts of the pages from the catalog where it has their keys, and from the library otherwise. See [Texts and catalogs](#texts-and-catalogs). |

`advanced_field()` returns the checkbox `uc.expert` of the advanced setup, with its label in every language of the library,
for an intro page built with `DriverMetadata::with_setup_form`. The intro page in `driver.json` needs the same
checkbox written out, see [The intro page](pages.md#the-intro-page).

The ids of the fields of the library start with `uc.`, so they can't clash with the driver's on the same page; the
module `field_ids` has them for tests: `uc.expert` on the intro page, `uc.mode` on the advanced page (`search`,
`address`, `restore`), `uc.action` in the menu, `uc.device` on the device page, `uc.address` on the address page,
`uc.choice` for the found devices (`uc.choice.<device id>` for a checkbox each), `uc.config` on the backup and the
restore page, `uc.log_level`, and `uc.info` for the note at the top of a page. A field of the driver whose id starts with `uc.` is left out of the pre-search page
and the choice page, with an error in the log.

The backup is the list of devices as JSON, in the form the `DeviceStore` keeps them, in a text field to copy; it changes
nothing. The restore page has the same field, empty: a list pasted there replaces all devices. A text that is not a list
of devices, a device without an id, or an id twice is refused on the same page, and nothing changes. The backup contains
what the devices store, credentials included, and its note tells the user to keep the text private. Both are in the
advanced setup only; a first setup restores with the mode `restore` of the advanced page.

## `DeviceSetup`

The part of the setup that differs from driver to driver.

| Item | Kind | What it is |
|---|---|---|
| `type Device` | required | A configured device, as it is stored. Implements `config::DeviceConfig`: `Serialize`, `Deserialize`, `Clone`, `PartialEq`, an `id`, a `name`, and optionally `matches`, for a device with several ids. |
| `type Found` | required | What `discover` knows of a device and `pair` needs. Often `Device` itself. |
| `const SETTINGS_PAGES` | optional | The names of the settings pages, in their order. Each name is given to `settings_form` and `apply_settings`, and the page has the id `settings.<name>`. Default: `["settings"]`. |
| `search_form(&self, &SearchContext)` | optional, declared page | The pre-search page: what the search needs, such as an account or a region. Its values are in `Search::values`. In the advanced setup its fields follow the address on the address page. A field `address` of its own stays the driver's: `Search::address` is `None` on the normal path. On the address page, `SearchContext::address_page` is `true`: leave out a field there that duplicates the address. Default: `None`, no page. |
| `discover(&self, &Search)` | required, no page | The devices for what the user entered: the device at `Search::address`, or without one the devices in the network. Returns `Candidate`s. Nothing found, or an error of the kind `InvalidInput`, shows the pre-search page or the address page again with the message; without either, a page says that nothing was found, and its Next searches again. Other errors end the setup. |
| `pair(&self, &mut SetupUi, Found)` | required, conversation | Sets the chosen device up and returns it as it is stored. A device that needs no pairing is returned at once. In a first setup or a reset, the configured devices are replaced only after the last step, so the running driver is still connected to them meanwhile: a device that accepts one connection only may need the driver to let go of it first. |
| `settings_form(&self, page, &Device, &SettingsContext)` | optional, declared page | The form of the settings page for the device, or `None` to skip it. `SettingsContext::is_new()` is `true` after the pairing and `false` from the menu; `SettingsContext::expert()` is `true` in the advanced setup. Without I/O. Default: `None` for every page, so no settings pages and no `configure`. |
| `apply_settings(&self, page, Device, &InputValues)` | optional, declared page | Returns the device with the values of the page. An error of the kind `InvalidInput`, also from `InputValues::parse`, shows the same page again with the message. Other errors end the setup. Default: the device unchanged. |
| `attention(&self, &Device)` | optional | A reason why a configured device needs the user, such as "Pair again" for a TV that rejected the pairing. The device page lists the device as `! <name> (<id>): <reason>`, in each language of the reason, and an own action for a device preselects the first marked device. From what the driver knows while it runs, or from the stored device. Without I/O. Default: `None`. |
| `menu_actions(&self)` | optional | The driver's own entries in the menu, after those of the library. An id of the library (`configure`, `add`, `remove`, `reset`, `backup`, `restore`, `log_level`) is left out, with an error in the log. Default: none. |
| `action(&self, &mut SetupUi, action, Option<Device>)` | optional, conversation | Runs the own action with the id `action`. `device` is the device the user chose for an action made with `MenuAction::for_device`. Returns the device to store, or `None` to change nothing. Default: not supported. |
| `check_restore(&self, &[Device])` | optional | Checks the devices of a backup before they replace the configured devices, after the library's checks and only for a backup that differs from them: for what only the driver can tell, such as a key that does not load. An error of the kind `InvalidInput` shows the restore page again with the message and the pasted text, and nothing is replaced; name the device and the problem, never a value. Other errors end the setup. Default: every backup is accepted. |
| `merge(&self, Option<&Device>, &Device, Device)` | optional | The device to store in place of a stored one with its id, after the settings pages, an own action or a pairing: from the device before the setup, the device as it is stored at that moment and the device of the setup. Keeps what the running driver stored meanwhile. Without I/O. Default: the device of the setup. |

What a returned device does:

- **From `pair` and `apply_settings`:** it is stored at the end of the setup. When the user adds a device, an id of a
  configured device is refused as already configured. When the user configures a device, the device returned takes
  its place, also with another id, unless the id is of another configured device.
- **From `action` with a device:** it takes the place of the chosen device; an id of another configured device is
  refused. **Without a device:** it is added, or replaces the device with its id; with `single_device` it replaces the
  one device.

A device returned with the id of a configured one reaches the running driver as `DeviceChange::Updated`, with the
device as it was and as it is now.

The setup works on a copy of a configured device. What the running driver stores for it meanwhile, such as an address
it learned with `DeviceStore::update`, is lost unless `merge` keeps it. The flow calls `merge` when it stores a device
in place of a stored one with the same id, in the same change of the store: after the settings pages, an own action,
or the pairing of a device that is configured already, as in a reset. It gets three devices:

- `before`: the device as it was stored when the setup took its copy: when the user chose it on the device page, or
  else when the first pairing or the own action started. With several devices paired in one setup, it is older than the
  pairing of the later ones. `None` if the device was stored only after that;
- `stored`: the device as it is stored now. What differs from `before` is the driver's;
- `edited`: the device of the setup. What differs from `before` is the user's or the pairing's. After a pairing it is
  the device `pair` returned, not a copy of `before`: compare only the values that `pair` and the settings pages set.

```rust
fn merge(&self, before: Option<&Tv>, stored: &Tv, edited: Tv) -> Tv {
    // The address the driver learned, unless the setup changed it as well.
    let changed_by_setup = before.is_some_and(|before| before.address != edited.address);
    match changed_by_setup {
        true => edited,
        false => Tv { address: stored.address.clone(), ..edited },
    }
}
```

A restored or new device is stored as the setup made it.

A panic in a method is caught as one in a `SetupFlow`: the setup ends with an error the user sees. This needs
unwinding; built with `panic = "abort"`, the driver ends instead.

## `SettingsContext`

What a settings page is built for, given to `settings_form`.

| Method | Returns |
|---|---|
| `is_new()` | `true` after the pairing, `false` when the user configures the device from the menu. |
| `expert()` | Whether this is the advanced setup, ticked on the intro page. |
| `SettingsContext::new(is_new, expert)` | A context for a unit test of `settings_form`. |

## `SearchContext`

What the pre-search page is built for, given to `search_form`.

| Method | Returns |
|---|---|
| `adding()` | `true` when the user adds a device to the configured ones, `false` in a first setup or a reset. |
| `expert()` | Whether this is the advanced setup. |
| `address_page()` | `true` for the address page of the advanced setup, `false` for the pre-search page. |
| `SearchContext::new(adding, expert)` | A context for a unit test of `search_form`; `.for_address_page()` for the address page. |

## `Candidate`

`Candidate::new(id, label, found)`: a device that `discover` found. `id` is the id the device will have when it is
stored: it tells whether the device is configured already. `label` is the text the user chooses it by. `found` is given
to `pair`.

## `Search`

What the user entered for the search, for `discover`.

| Method | Returns |
|---|---|
| `address()` | The address the user entered on the address page of the advanced setup, without spaces around it, or `None`: then search the network. |
| `values()` | The values of the pre-search page or the address page, and of the intro page. A later page wins for the same id. |
| `discovery()` | `discovery::Discovery`, to search the network with mDNS. |
| `language()` | The language of the user, such as `en` or `de_CH`, if the Remote told it. |
| `expert()` | Whether this is the advanced setup. |

## `SetupUi`

The pages of a conversation, in `pair` and `action`. It shows pages and does nothing else with the setup.

| Method | What it does |
|---|---|
| `ask(form)` | Shows a form and returns the values. |
| `ask_again(message)` | Shows the form of the last `ask` again, unchanged, with the message, and returns the new values. The Remote keeps what the user entered. Without an `ask` before it in the same conversation, the setup fails with `Other` and an error in the log. |
| `confirm(page)` | Shows a confirmation and returns when the user continues. To show it again with what went wrong, give it a `Confirmation::error`. A declined confirmation fails as aborted. |
| `wait_for(page, work)` | Shows a confirmation while the work runs, and returns the value of the work when it is done, without waiting for the user. The next page or the result replaces the page. If the user continues first, the work goes on. Declined or aborted: the work is dropped, and it fails as aborted. No time limit of its own; the setup timeout applies if one is set. |
| `answers()` | The values entered before the conversation: of the intro page, the pre-search or the address page and the choice page; a later page wins for the same id. In an action, the values of the intro page. |
| `expert()` | Whether this is the advanced setup: the conversation may ask for more. |
| `discovery()` | `discovery::Discovery`, to find devices in the network. |
| `language()` | The language of the user, if the Remote told it. |
| `text(key)` | The text of a key of the catalog given with `with_texts`, or else of the library, in every language that has it. |
| `format(key, &args)` | The text of a key with the values of its parameters (`i18n::Args`). |

The questions fail as aborted when the setup is aborted, and are cancel safe as those of a `SetupContext`.

## `MenuAction`

| Constructor | An entry of the menu |
|---|---|
| `MenuAction::new(id, label)` | An action without a device, such as showing the information of a hub. `action` gets `None`. |
| `MenuAction::for_device(id, label)` | An action for a configured device, which the user chooses on the device page after the menu. Offered only when a device is configured. |

`.advanced()` on either offers the action only in the menu of the advanced setup. The id is the value of the field `uc.action` of the menu, and is given to `DeviceSetup::action`.

## `SetupFlow` and `SetupContext`

A `SetupFlow` has one method, `run(&self, ctx: SetupContext)`. A function or closure
`Fn(SetupContext) -> impl Future<Output = Result<(), SetupError>>` is a flow; `DeviceSetupFlow` is one too.

| Method of `SetupContext` | What it does |
|---|---|
| `values()` | The values of the intro page. |
| `reconfigure()` | Whether the driver is set up already and the user wants to change its configuration. |
| `language()` | The language of the user, if the Remote told it. |
| `ask(form)` | Shows a form and returns the values. |
| `ask_again(form, message)` | Shows a form again with a message that says what was wrong, and returns the new values. Send the same form: the Remote keeps what the user entered. |
| `confirm(page)` | Shows a confirmation and returns when the user continues. Declined: fails as aborted. |
| `wait_for(page, work)` | As `SetupUi::wait_for`. |
| `discovery()` | `discovery::Discovery`, to find devices in the network. |
| `integration()` | The `IntegrationHandle` of the running driver, to add devices and entities; it works after the flow has returned too. |
| `aborted()` | Waits until the setup is aborted. For work that is no question: `tokio::select!` it with the work. |
| `is_aborted()` | Whether the setup is aborted. Check it before storing. |
| `abort_signal()` | An `AbortSignal` (`aborted()`, `is_aborted()`), to wait for the abort while the context is lent to another call. |

`ask`, `ask_again`, `confirm` and `wait_for` are cancel safe: a flow can give a question up, with
`tokio::time::timeout` for example, and the next question gets the answer to its own page. One case remains, because
the answer of the Remote does not say which page it answers: a late answer to the page given up that reaches the
driver after the next page was sent counts for the next page, if both pages are of the same kind. Give the user time
to answer before giving a question up, and check the values a form returns.

## Forms and fields

`Form::new(title)`, then `.field(field)` for each field, in order. `Form::id(id)` names the page in the log of the
driver; the id is not sent to the Remote. A field has an id, by which the flow reads its value, and a label.

| Field | Constructor | Options |
|---|---|---|
| One line of text | `Field::text(id, label)` | `.value(initial)`, `.pattern(regex)`: the text must match before the user can continue |
| A password, hidden while typed | `Field::password(id, label)` | `.value`, `.pattern` |
| Several lines | `Field::textarea(id, label)` | `.value`; a pattern is ignored |
| A number | `Field::number(id, label, initial)` | `.min`, `.max`, `.steps`, `.decimals` (without it the number is whole), `.unit` |
| A checkbox | `Field::checkbox(id, label, checked)` | none; the value is `true` or `false` |
| A choice of one item | `Field::dropdown(id, label, [(item_id, item_label), …])` | `.selected(item_id)`; without it the first item is selected: the library sends its id as the value |
| A text to read | `Field::label(id, label, text)` | none; it has no value |

The option methods are on `TextField`, `NumberField` and `DropdownField`; each converts into a `Field`. A PIN or a code
is text: a number field would lose a leading zero.

## `Confirmation`

A page that asks the user to do something and continue.

| Method | What it does |
|---|---|
| `Confirmation::new(title)` | A confirmation page with a title. |
| `.message(text)` | The text below the title. Markdown is supported. |
| `.image(base64)` | An image below the message: a PNG or JPEG, base64 encoded, at most 32768 characters. A larger one is left out with a warning. |
| `.footer(text)` | The text below the message and the image. Markdown is supported. |
| `.error(message)` | Shows the page with an error that says what went wrong, to show it again. Works with `confirm` and `wait_for`. A Remote with an Integration API older than 0.19 gets the error at the top of the message. |
| `.id(id)` | Names the page in the log of the driver. Not sent to the Remote. |

## `InputValues`

The values the user entered on a page, by the id of the field. The Remote sends every value as text: a number as its
digits, a checkbox as `true` or `false`, a dropdown as the id of the selected item.

| Method | Returns |
|---|---|
| `get(id)` | `Option<&str>`: the value, if the page had the field. |
| `text(id)` | The value, or an error of invalid input that names the field. |
| `parse::<T>(id)` | The value parsed with `FromStr`, spaces around it ignored, or an error of invalid input that names the field and not the value. |
| `checked(id)` | Whether a checkbox is checked. A missing field is not. |
| `iter()` | All ids and values, in no particular order. |

`InputValues` implements `FromIterator<(K, V)>` for tests: `[("port", "8080")].into_iter().collect()`. The values are
often secrets: `Debug` prints only the ids, and a driver should not log them either.

## Errors

A `SetupError` has a kind (`SetupErrorKind`) and optionally a message for the user. `kind()` and `message()` read
them.

| Constructor | Kind | For |
|---|---|---|
| `SetupError::not_found(message)` | `NotFound` | The device or service could not be found. |
| `SetupError::connection_refused(message)` | `ConnectionRefused` | It was found but cannot be reached. |
| `SetupError::authorization(message)` | `AuthorizationError` | It rejected the credentials or the pairing. |
| `SetupError::timeout(message)` | `Timeout` | It did not answer in time. |
| `SetupError::invalid_input(message)` | `InvalidInput` | What the user entered cannot be used. In the standard flow it shows the pre-search, the address or a settings page again; in a conversation or an own flow, use `ask_again` to let the user correct it. |
| `SetupError::already_configured()` | `AlreadyConfigured` | The device is configured already. |
| `SetupError::not_supported()` | `NotSupported` | The driver does not support what was asked for. |
| `SetupError::aborted()` | `Aborted` | The setup was aborted. The questions return it; return it with `?`. |
| `SetupError::other(message)` | `Other` | Anything else. An error of the library (`ucr_integration::Error`) converts into it, so `?` works on the handles. |

A message is a `Text`: a `&str` is English, `Text::en("…").with("de", "…")` has more languages, and a catalog gives
every language it has. A Remote with an Integration API older than 0.19 does not know `INVALID_INPUT`,
`ALREADY_CONFIGURED` and `NOT_SUPPORTED`: it gets `OTHER` with the message.

## Abort and timeout

- **What aborts a setup:** the user, the Remote and its UI's own timeout, a Remote that disconnects, a new setup of
  the same Remote, and a setup timeout if the driver sets one. There is none by default: the UI's timeout depends on
  the power supply of the Remote, and while it charges there is no limit. Set one with
  `IntegrationBuilder::setup_timeout(duration)` or `UC_SETUP_TIMEOUT` in seconds; zero, or neither, is no limit. A
  setup that times out ends with `TIMEOUT` at the Remote.
- **What the driver sees:** the question it waits on, or its next one, fails with `SetupError::aborted()`. Return it
  with `?`.
- **The standard flow** drops the call of `discover`, `pair`, `apply_settings` or `action` at once, and stores nothing.
- **An own flow** returns the error, waits for `SetupContext::aborted` next to work that is no question, and checks
  `is_aborted` before it stores.
- **After 5 seconds**, a flow that has not returned is dropped: its local variables are dropped, the code after its
  current `await` does not run. Cleanup that must happen belongs in a `Drop`, as the `Pairing` of `setup_media`.

## Texts and catalogs

Every title, label and message is a `Text`. The texts of a driver come from a catalog (`i18n::Catalog`), never from
code ([ADR 0009](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/docs/adr/0009-texts-come-from-catalogs-in-icu-messageformat.md)): one JSON document per language, named
by the language code of the Remote (`en_US.json`, `de_DE.json`), with ICU MessageFormat values. English is the
source and the fallback.

- `Catalog::builder().language("en_US", include_str!(…))` builds the documents into the binary, as the examples do.
  `Catalog::from_dir(path)` reads them from a directory, where a new language is a new file.
- `catalog.text("pin.title")` and `catalog.format("pin.text", &Args::new().with("name", name))` give a `Text` in every
  language of the catalog.
- The pages of the standard flow have the texts of the library (`Catalog::library`), in every language it has, under
  the keys `setup.devices.…`. `DeviceSetupFlow::with_texts` lays the driver's catalog over them: a key the driver's
  catalog has replaces the text of the library **in the languages of the driver's catalog**; the other languages keep
  the text of the library. Word a text for every language the driver ships, or the user may read the library's
  original wording in another language.
- `SetupUi::text` and `SetupUi::format` read the driver's own keys from the catalog of `with_texts`.

## Testing a flow

- **Declared pages** are plain functions: call `settings_form` and `apply_settings` with values collected into
  `InputValues`, as the tests of [`setup_receiver`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/setup_receiver.rs) do.
- **The driver's part** (`discover`, `pair`, the own actions) runs with a `SetupScript`, which answers the pages from a
  script; see [Testing a driver](../testing.md#the-drivers-part-of-a-setup-setupscript).
- **The whole flow** runs against `RemoteSimulator` of the crate `ucr-integration-testing`, which plays the Remote. Start
  the driver with the flow on a free local port, connect the simulator, and run the setup with `start_setup`, or send its messages yourself.
  [`tests/device_setup.rs`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/tests/device_setup.rs) tests the standard flow this way, and
  [`tests/setup.rs`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/tests/setup.rs) own flows. Keep the store of the test in a directory
  of its own (`DeviceStore::with(ConfigStore::at(path))`). A page that moves on by itself may take longer than the
  simulator waits by default: set a longer wait with `RemoteSimulator::builder(addr).timeout(…)`.

The messages of a setup:

| Step | Message |
|---|---|
| Start | request `setup_driver` with `{ "setup_data": { … }, "reconfigure": false }` |
| A page | event `driver_setup_change` with `state` `WAIT_USER_ACTION`, and `require_user_action.input` for a form or `.confirmation` |
| A page shown again | the same, with `error` `INVALID_INPUT` and `error_message` |
| Answer a form | request `set_driver_user_data` with `{ "input_values": { "<id>": "<value>" } }` |
| Answer a confirmation | request `set_driver_user_data` with `{ "confirm": true }` |
| Abort | event `abort_driver_setup` with `{ "error": "NONE" }` |
| End | event `driver_setup_change` with `event_type` `STOP` and `state` `OK`, or `ERROR` with `error` |
