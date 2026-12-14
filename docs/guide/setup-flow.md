# Writing the setup of a driver

This guide is for developers who write the setup of a driver with `ucr-integration`. It explains how a setup runs on
the Remote, the two ways to write one, and walks through the examples. The reference at the end lists every part of
the setup API. The types are in `ucr_integration::setup` unless the text says otherwise; their documentation is in the
crate (`cargo doc --open -p ucr-integration`).

The code excerpts are copied from the [examples](../../crates/ucr-integration/examples). The examples are the source:
they compile, run and are kept up to date with the library.

- [How a setup runs on the Remote](#how-a-setup-runs-on-the-remote)
- [Two ways to write a setup](#two-ways-to-write-a-setup)
- [The standard flow](#the-standard-flow)
- [The examples](#the-examples)
- [Feature and example](#feature-and-example)
- [Reference](#reference)

## How a setup runs on the Remote

1. **The first page** is part of the driver metadata: `DriverMetadata::with_setup_form`, or `setup_data_schema` in
   `driver.json`. The Remote shows it before the driver is involved, and keeps it until the version of the driver
   changes. Make it a static page that says what the driver does and what the user needs for the setup. A driver
   with a setup flow but without this page gets a page of the library that says how to start the setup.
2. **The user starts the setup.** The Remote sends the values of the first page, whether the driver is set up already
   (a reconfiguration), and the language of the user. The library starts the setup flow of the driver on a task of
   its own.
3. **The flow shows pages.** A page is a form with fields (`Form`) or a confirmation (`Confirmation`). Each question
   sends a page and returns when the user has answered. A page can be shown again with an error. While the flow works
   without a page, the library tells the Remote every 10 seconds that it is still working.
4. **The flow returns.** `Ok(())` completes the setup. An error (`SetupError`) ends it, and the Remote shows the error.

The library does the work of the Integration API: it answers the requests, sends the pages and the result, waits
100 ms after an answer for a Remote whose web configurator can miss a page that comes at once, and ends the setup on
an abort or a timeout.

**Abort and timeout.** The setup ends when the user aborts it, when the Remote disconnects, when the same Remote starts
another setup, or when the UI aborts it after its own timeout. The UI's timeout depends on the power supply of the
Remote, so the library sets none by default. A driver can set one with `IntegrationBuilder::setup_timeout`,
overridden by the environment variable `UC_SETUP_TIMEOUT` in seconds; zero is no limit. The flow
sees it as a `SetupError` of the kind `Aborted` from the question it waits on, or from its next one. A flow that has
not returned 5 seconds after the abort is dropped. What has to end with the setup, such as a pairing mode of the
device, belongs in a value that ends it when it is dropped. See [Abort and timeout](#abort-and-timeout).

**One setup at a time.** While a setup runs, another Remote that starts one gets `SERVICE_UNAVAILABLE`. A new setup of
the same Remote aborts the old one, and starts after the old flow has returned.

## Two ways to write a setup

| The driver has | Use | The driver writes |
|---|---|---|
| Devices that are found, paired, configured and stored: TVs, players, hubs, receivers, also one device or an account | the standard flow: `DeviceSetupFlow` with a `DeviceSetup` | how a device is found (`discover`), paired (`pair`) and configured (settings pages), and its own menu entries |
| A setup that fits no such outline | an own flow: a `SetupFlow`, often an `async fn` that takes a `SetupContext` | the whole conversation, top to bottom |

Both are given to `IntegrationBuilder::setup`. The standard flow is an own flow too: `DeviceSetupFlow` implements
`SetupFlow`. [ADR 0006](../adr/0006-a-setup-flow-is-one-asynchronous-function.md) explains the decision.

Start with the standard flow. It has the menu of a later setup, the search, the choice of a device, the backup and the
storage, in every language of the library, and the driver cannot get them wrong.

## The standard flow

### What the user sees

**A first setup**, after the first page:

1. **Search** (`search`): an address that may stay empty, and the fields the driver adds with `search_field`. Without
   a search page (`without_search_page`), the setup starts at the next step.
2. **Discover** (`discover`, no page): the driver finds the devices for the search. Nothing found, or an address the
   driver rejects, shows the search page again with the message.
3. **Choice** (`choice`): a dropdown of the found devices, or a checkbox per device with `select_many`, and the fields
   the driver adds with `choice_field`. Not shown for the one device at an entered address, unless the driver added a
   field to it.
4. **Pair** (`pair`): the driver sets the chosen device up, with the pages it needs.
5. **Settings** (`settings.<page>`): the driver's settings pages, in the order of `SETTINGS_PAGES`. A page without a
   form is skipped.
6. **Store** (`store`, no page): the library stores the device in place of all devices stored before.

With `select_many`, steps 4 and 5 run for each chosen device, and all are stored together.

**A later setup** starts with the **menu** (`menu`): a dropdown of the actions (`action`). `configure` is selected
when it is offered, `add` otherwise, and `reset` for `single_device` without settings:

| Action | Offered when | What it does |
|---|---|---|
| `configure` | a configured device has a settings form | asks for the device, then its settings pages, then store |
| `add` | not `single_device` | the steps of a first setup; the device is added to the others |
| `remove` | a device is configured, not `single_device` | asks for the device, then removes it |
| `reset` | a device is configured, or `single_device` | the steps of a first setup; replaces all devices |
| `backup_restore` | always | the devices as JSON text to copy; a list pasted back replaces them |
| the driver's own actions | `menu_actions`; one made with `MenuAction::for_device` only when a device is configured | for `MenuAction::for_device`, asks for the device; then the driver's conversation `action`, then store what it returns |

An action for a device asks for the device on the **device page** (`device`): a dropdown of the configured devices
(`device`), titled with the label of the action. For `configure` it lists only the devices with a settings form. With
one device to choose from, and always with `single_device`, the page is skipped. The other actions need no device and
show no device page. The Integration API cannot show a field depending on another one, so the menu cannot ask for a
device only for some actions.

With `with_log_level`, the menu has the action `log_level` as its last entry. It shows a page where the user overrides
the log level of the driver or sets it back. It needs no device.

**Enhanced options.** With `with_expert_options`, a checkbox `expert` ("Configure enhanced options") is on the first
page of a first setup (the search page, or the choice page without one) and in the menu of a later setup. It doesn't
replace anything: the chosen action runs as without it, and the driver decides what more to show. The driver learns
the choice in every call where it could show more:

| Where | How |
|---|---|
| `settings_form` | `SettingsContext::expert()`: return more fields, or a page only then |
| `pair` and `action` | `SetupUi::expert()`: ask more in the conversation |
| `discover` | `Search::expert()` |

In the menu it counts for `add`, `configure`, `reset` and the own actions; `remove` and `backup_restore` ignore it.
`configure` is offered if a configured device has a settings form with or without the enhanced options. If the user
chooses it without them and only the enhanced options have a form, the menu is shown again with a message.

The steps are logged at debug level with their name and the id of their page: `menu`, `device`, `search`, `discover`,
`choice`, `pair`, `settings.<page>`, `action`, `backup`, `log_level` and `store`.

### Three kinds of page

| Kind | Pages | Built by | Shown, shown again and aborted by |
|---|---|---|---|
| Library page | menu, device, search, choice, backup, log level | the library; the driver adds fields with `search_field` and `choice_field` | the library |
| Declared page | the settings pages, named in `SETTINGS_PAGES` | the driver: `settings_form` returns the form, `apply_settings` takes the values | the library |
| Conversation | the pages of `pair` and `action` | the driver, through `SetupUi` | the driver, through `SetupUi` |

A declared page is a form in and values out: the library shows it, shows it again when the values are rejected, and
handles the abort. A pairing is a conversation, because a session with the device spans its pages: a PIN, a
confirmation on the device, a wait for the device.

### The rules

- **The library stores, the driver never stores.** The devices are stored in the step `store`, after the last page,
  and only if the setup was not aborted. The running driver learns of them from `DeviceStore::changes`, as
  [`devices.rs`](../../crates/ucr-integration/examples/devices.rs) shows.
- **The driver holds a `SetupUi` only in a conversation:** in `pair` and `action`. `discover` gets a `Search` and shows
  no page. `settings_form` is a plain function without I/O; the library also calls it to know whether the menu offers
  `configure`. `apply_settings` shows no page.
- **The library drops the call when the setup is aborted:** `discover`, `pair`, `apply_settings` and `action`. Do not
  catch the abort; end what has to end in a `Drop`.
- **Invalid input shows a page again where the library owns the page.** An error of the kind `InvalidInput` from
  `discover` shows the search page again with its message, and from `apply_settings` the same settings page. Any other
  error ends the setup. In a conversation, the driver shows its page again itself, with `SetupUi::ask_again` or
  `Confirmation::error`.
- **The id of a device is its identity.** `Candidate::new` takes the id the device will have when it is stored
  (`DeviceConfig::id`). A device found twice with the same id is left out with a warning. When the user adds a device,
  devices that are configured already are left out of the choice. A device that `pair`, `apply_settings` or `action`
  returns with the id of another configured device is refused as already configured.
- **The values of earlier pages are kept.** `Search::values` has the values of the first page and of the search page;
  `SetupUi::answers` also those of the choice page. A later page wins for the same id. In an action, `answers` has the
  values of the first page.

## The examples

Each example simulates its devices in the process: no hardware is needed. Run one, register it in the Remote as an
external integration with the URL `ws://<address of this computer>:<port>`, and start its setup. Each has its own port,
so several can run at once. Its first page says what it shows, and its texts are in
[`examples/locales`](../../crates/ucr-integration/examples/locales), in English and German.

| Example | Port | Shows |
|---|---|---|
| [`setup_tv`](../../crates/ucr-integration/examples/setup_tv.rs) | 9101 | the smallest standard flow: one device, an address, no pairing, one settings page |
| [`setup_media`](../../crates/ucr-integration/examples/setup_media.rs) | 9102 | a pairing that is a conversation, a choice field, an own action for a device |
| [`setup_hub`](../../crates/ucr-integration/examples/setup_hub.rs) | 9103 | several devices at once, a page that moves on by itself, own actions, backup and log level pages |
| [`setup_receiver`](../../crates/ucr-integration/examples/setup_receiver.rs) | 9104 | several settings pages with validation, `configure`, unit tests of the declared pages |
| [`setup`](../../crates/ucr-integration/examples/setup.rs) | 9095 | an own flow with a `SetupContext` |
| [`devices`](../../crates/ucr-integration/examples/devices.rs) | 9094 | the standard flow with a running driver that follows the stored devices |

```shell
cargo run --example setup_tv
```

### `setup_tv`: the smallest standard flow

A TV with an IP address and a pre-shared key, one per driver. The TV answers at any IPv4 address; its key is `0000`.

The flow has one device (`single_device`): the menu of a later setup has no `add` and no `remove`, no device page
follows an action, and a new setup replaces the TV. The search page gets an own field for the key, and the catalog of the
example words the note of the search page for TVs:

```rust
let key = Field::password("key", texts.text("search.key")).pattern("^[0-9]{4}$");
let setup = TvSetup {
    texts: texts.clone(),
};
let flow = DeviceSetupFlow::new(setup, tvs.clone())
    .single_device()
    .search_field(key)
    // The catalog has its own note for the address of the search page,
    // `setup.devices.address.note`.
    .with_texts(&texts);
```

`discover` gets what the user entered. It rejects an address that is not one, and a wrong key, with an error of
invalid input: the library shows the search page again with the message, and the user corrects it. Without an address
it finds nothing, and the library shows the search page again with "No device was found.":

```rust
let Some(address) = search.address() else {
    return Ok(Vec::new());
};
// An error of invalid input shows the search page again with its message.
let address: Ipv4Addr = address
    .parse()
    .map_err(|_| SetupError::invalid_input(self.texts.text("error.not_an_address")))?;
// The value of the own field of the search page. A real driver asks the TV with it.
if search.values().get("key") != Some(KEY) {
    return Err(SetupError::invalid_input(
        self.texts.text("error.wrong_key"),
    ));
}
```

One device at an entered address needs no choice page. The TV needs no pairing: `pair` returns it at once. The one
settings page is the default of `SETTINGS_PAGES`, `settings`; it follows the pairing, and the menu offers it as
`configure`:

```rust
async fn pair(&self, _ui: &mut SetupUi, tv: Tv) -> Result<Tv, SetupError> {
    // No pairing: the key was all the TV needs.
    Ok(tv)
}

fn settings_form(&self, _page: &str, tv: &Tv, _ctx: &SettingsContext) -> Option<Form> {
    let texts = &self.texts;
    // The pattern keeps the user from leaving the name empty.
    let name = Field::text("name", texts.text("settings.name"))
        .value(&tv.name)
        .pattern(r".*\S.*");
    let wake = Field::checkbox("wake_on_lan", texts.text("settings.wake"), tv.wake_on_lan);
    let form = Form::new(texts.text("settings.title")).field(name);
    Some(form.field(wake))
}
```

### `setup_media`: a pairing that is a conversation

Media players that pair like an Apple TV. Two are found in the network; the PIN is `1234`, and the imaginary user
forgets to allow the Remote the first time.

There is no search page: the setup starts with the choice of the found players. The choice page has an own checkbox,
which `pair` reads from `SetupUi::answers`:

```rust
let flow = DeviceSetupFlow::new(setup, players.clone())
    .without_search_page()
    .choice_field(global_volume)
    // `SetupUi::text` reads the texts of the conversation from it.
    .with_texts(&texts);
```

`Found` is a type of its own: what the search knows of a player. `pair` turns it into the stored `Player`:

```rust
async fn pair(&self, ui: &mut SetupUi, found: Found) -> Result<Player, SetupError> {
    let credentials = pair_player(ui, &found).await?;
    Ok(Player {
        id: found.id,
        name: found.name,
        address: found.address,
        credentials,
        // The own field of the choice page.
        global_volume: ui.answers().checked("global_volume"),
    })
}
```

The conversation has three pages. A wrong PIN shows the form again with `ask_again`; the Remote keeps what the user
entered. After three wrong PINs the setup ends with an authorization error. The confirmation is shown again with an
error until the player has seen the user allow it. The last page moves on by itself when the player has stored the
pairing (`wait_for`):

```rust
let mut input = ui.ask(form).await?;
let mut tries = 1;
while !pairing.pin_is_right(input.text("pin")?) {
    if tries == TRIES {
        return Err(SetupError::authorization(ui.text("pin.too_many")));
    }
    tries += 1;
    // The same form again, with the message. The Remote keeps what the user entered.
    input = ui.ask_again(ui.text("pin.wrong")).await?;
}

// The user allows the Remote on the screen of the player, then continues. Until the
// player has seen it, the same page again with an error.
let page = Confirmation::new(ui.text("allow.title"))
    .id("allow")
    .message(ui.format("allow.message", &name))
    .footer(ui.text("allow.footer"));
ui.confirm(page.clone()).await?;
while !pairing.allowed() {
    ui.confirm(page.clone().error(ui.text("allow.not_yet")))
        .await?;
}

// A page while the player stores the pairing: it moves on by itself.
let page = Confirmation::new(ui.text("finish.title"))
    .id("finish")
    .message(ui.format("finish.message", &name));
let credentials = ui.wait_for(page, pairing.finish()).await?;
```

The texts come from `SetupUi::text` and `SetupUi::format`: the catalog given with `with_texts`, laid over the one of
the library.

**Abort.** The player is in pairing mode while the value `pairing` lives. When the user aborts the setup, the library
drops the call of `pair`, and with it `pairing`, whose `Drop` ends the pairing mode. The driver does nothing else for
the abort.

The menu of a later setup has an own action for a player, which pairs it again. With several players, the user
chooses the player on the device page. The library stores the player it returns in place of the chosen one:

```rust
fn menu_actions(&self) -> Vec<MenuAction> {
    vec![MenuAction::for_device(
        "pair_again",
        self.texts.text("menu.pair_again"),
    )]
}
```

### `setup_hub`: several hubs, a page that moves on by itself

Hubs that are linked with a button, as Philips Hue bridges are. Two are found in the network, any other by its IP
address. The imaginary user presses the link button too late the first time.

The user can tick several hubs (`select_many`): each is linked and configured in turn, and all are stored in one
write. If one fails, none is stored. The menu also offers the log level (`with_log_level`):

```rust
let flow = DeviceSetupFlow::new(HubSetup { texts }, hubs.clone())
    .select_many()
    // The menu of a later setup also offers the log level, as its last action.
    .with_log_level(log);
```

Linking shows a page with a picture of the button while the driver asks the hub for a key. The page moves on by itself
when the hub gives one. When the hub saw no press, the same page is shown again with an error:

```rust
let mut page = Confirmation::new(self.texts.text("link.title"))
    .id("link")
    .message(self.texts.format("link.message", &name))
    .image(LINK_BUTTON);
for attempt in 1..=TRIES {
    // The page is shown while the driver asks the hub for a key.
    match ui.wait_for(page.clone(), request_key(hub, attempt)).await? {
        Some(key) => return Ok(key),
        None => page = page.error(self.texts.text("link.not_pressed")),
    }
}
Err(SetupError::timeout(self.texts.text("link.timeout")))
```

If the user selects *Next* before the hub gave a key, the Remote waits for the next page as after any page.

The settings page has a number with a range and a unit, a dropdown with the stored value selected, and a checkbox. The
menu has two own actions: one for a hub, chosen on the device page, which links it again and changes it, and one
without a hub, which shows no device page and changes nothing:

```rust
fn menu_actions(&self) -> Vec<MenuAction> {
    vec![
        MenuAction::for_device("link_again", self.texts.text("menu.link_again")),
        MenuAction::new("search_lights", self.texts.text("menu.search_lights")),
    ]
}
```

An action returns the device to store, or `None` to store nothing. An action without a device that returns one adds
it, or replaces the device with its id.

### `setup_receiver`: several settings pages

AV receivers that need no pairing. Two are found in the network, any other by its IP address. Their settings are two
declared pages:

```rust
const SETTINGS_PAGES: &'static [&'static str] = &["connection", "zones"];
```

`settings_form` builds a page from the receiver as the earlier pages left it, or returns `None` to skip it. The page
`zones` is only for a receiver with more than one zone. `SettingsContext::is_new()` is `true` after the pairing and
`false` when the user configures the receiver from the menu; then the page `connection` also has the address:

```rust
"connection" => {
    let mut form = Form::new(texts.text("connection.title"));
    // A new receiver was just found at its address; a configured one may have
    // moved.
    if !ctx.is_new() {
        let address = Field::text("address", texts.text("connection.address"))
            .value(receiver.address.to_string());
        form = form.field(address);
    }
```

`apply_settings` returns the receiver with the values of the page. An error of invalid input shows the same page again
with the message; the Remote keeps what the user entered. `InputValues::parse` returns such an error for a value that
cannot be parsed, and the example adds a check that the page cannot do:

```rust
if input.get("address").is_some() {
    receiver.address = input.parse("address")?;
}
receiver.volume_step = input.parse("volume_step")?;
let startup: u8 = input.parse("startup_volume")?;
let max: u8 = input.parse("max_volume")?;
// A check the page cannot do: the same page again, with the message.
if startup > max {
    let args = Args::new().with("max", max);
    let message = self.texts.format("connection.too_loud", &args);
    return Err(SetupError::invalid_input(message));
}
```

The page `zones` has a text field per zone, `zone.0`, `zone.1` and so on; `InputValues::iter` reads them all.

Declared pages are plain functions, so they are tested without a Remote. `InputValues` can be collected from pairs of
field id and value. Run the tests with `cargo test --example setup_receiver`:

```rust
#[tokio::test]
async fn a_startup_volume_above_the_maximum_is_rejected() {
    let input: InputValues = [
        ("volume_step", "1.5"),
        ("startup_volume", "60"),
        ("max_volume", "50"),
    ]
    .into_iter()
    .collect();
    let error = setup()
        .apply_settings("connection", living_room(), &input)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), SetupErrorKind::InvalidInput);
}
```

### `setup`: an own flow

A flow of its own is an `async fn` that takes a `SetupContext` and reads top to bottom. The example asks for an
address, shows a page while it connects, asks for a PIN until it is right (`0815`), and asks for a confirmation:

```rust
// Work while a page is shown: the page moves on by itself when the work is done.
let address_arg = Args::new().with("address", address.as_str());
let connecting = Confirmation::new(texts.text("connect.title"))
    .message(texts.format("connect.message", &address_arg));
ctx.wait_for(connecting, connect(&address)).await?;
```

```rust
let mut input = ctx.ask(pairing.clone()).await?;
while input.text("pin")? != PIN {
    input = ctx
        .ask_again(pairing.clone(), texts.text("pairing.wrong_pin"))
        .await?;
}
```

A closure gives the flow what it needs: `.setup(move |ctx| setup(ctx, texts.clone()))`. An own flow stores its
configuration itself, with `config::ConfigStore` for example, and only if the setup was not aborted
(`SetupContext::is_aborted`).

## Feature and example

| Feature | Example |
|---|---|
| A static first page, `DriverMetadata::with_setup_form` | all |
| `DeviceSetupFlow::single_device` | `setup_tv` |
| The search page with an address, `Search::address` | `setup_tv`, `setup_hub`, `setup_receiver` |
| `DeviceSetupFlow::search_field`, `Search::values` | `setup_tv` |
| Nothing found, or a rejected address: the search page again | `setup_tv` |
| `DeviceSetupFlow::without_search_page` | `setup_media` |
| `DeviceSetupFlow::choice_field`, `SetupUi::answers` | `setup_media` |
| `DeviceSetupFlow::select_many` | `setup_hub` |
| `DeviceSetupFlow::with_texts`, `SetupUi::text`, `SetupUi::format` | `setup_media` (`with_texts` also `setup_tv`) |
| `DeviceSetupFlow::with_log_level`, the log level action | `setup_hub`, `devices` |
| `DeviceSetupFlow::with_expert_options`, `SettingsContext::expert`, a page only with the enhanced options | `devices` |
| The backup page | the menu of every standard flow |
| `DeviceSetup::Found` of its own type | `setup_media`, `setup_hub` |
| `pair` without pages | `setup_tv`, `setup_receiver` |
| `SetupUi::ask`, `SetupUi::ask_again` | `setup_media` |
| `SetupUi::confirm`, `Confirmation::error` | `setup_media` |
| `SetupUi::wait_for` | `setup_media`, `setup_hub`, `devices` |
| `Confirmation::error` with `wait_for`, `Confirmation::image` | `setup_hub` |
| `Form::id`, `Confirmation::id` | `setup_media`, `setup_hub` |
| Abort: a value that ends the pairing mode on `Drop` | `setup_media` |
| `SETTINGS_PAGES` with one page (the default) | `setup_tv`, `setup_hub` |
| `SETTINGS_PAGES` with several pages, a page skipped, `SettingsContext::is_new` | `setup_receiver` |
| `apply_settings` that rejects values | `setup_receiver`, `devices` |
| `configure` in the menu | `setup_tv`, `setup_hub`, `setup_receiver` |
| `MenuAction::for_device`, an action that changes the device | `setup_media`, `setup_hub` |
| `MenuAction::new`, an action that changes nothing | `setup_hub` |
| `InputValues::get`, `text`, `parse`, `checked` | `setup_tv`, `setup_hub`, `setup_receiver` |
| `InputValues::iter` | `setup_receiver` |
| `InputValues` from pairs (`FromIterator`), unit tests of declared pages | `setup_receiver` |
| `SetupError::invalid_input`, `authorization`, `timeout`, `not_supported` | `setup_tv`, `setup_media`, `setup_hub` |
| Fields: `text` with `value` and `pattern`, `password`, `number` with `min`, `max`, `steps`, `decimals`, `unit`, `checkbox`, `dropdown` with `selected`, `label` | `setup_tv`, `setup_hub`, `setup_receiver` |
| An own flow: `SetupContext::ask`, `ask_again`, `confirm`, `wait_for`, `reconfigure`, `language` | `setup` |
| The running driver follows the stored devices, `DeviceStore::changes` | `devices` |
| `SetupContext::aborted`, `abort_signal`, `is_aborted`; `Field::textarea` | the rustdoc of these items |
| `Search::discovery`, `SetupUi::discovery`, `SetupContext::discovery` | the rustdoc of the module `discovery`; the examples have no devices in the network |

## Reference

### `DeviceSetupFlow`

`DeviceSetupFlow::new(setup, devices)` makes the flow from the driver's `DeviceSetup` and the `config::DeviceStore`
that keeps the devices. Give it to `IntegrationBuilder::setup`. The options:

| Option | What it does |
|---|---|
| `search_field(field)` | Adds a field to the search page, below the address. Its value is in `Search::values` and in `SetupUi::answers`. |
| `without_search_page()` | No search page: `discover` searches the network at once, and the first page is the choice. Nothing found fails the setup as not found. |
| `choice_field(field)` | Adds a field to the choice page, below the choice. Its value is in `SetupUi::answers` while the driver pairs. With such a field, the choice page is also shown for the one device at an entered address. |
| `select_many()` | A checkbox per found device, with the id `choice.<device id>`. The chosen devices are paired and configured in turn and stored in one write; if one fails, none is stored. None ticked shows the page again. No effect with `single_device`. |
| `single_device()` | One device: no device page, and the menu has no `add` and no `remove`. `configure` and the own actions for a device get the stored device; a first setup, `reset` and a device returned by an own action without a device replace it. A backup with more than one device is refused. |
| `with_expert_options()` | A checkbox `expert` for enhanced options on the first page of a first setup and in the menu. The chosen action still runs; the driver shows more where `SettingsContext::expert`, `SetupUi::expert` or `Search::expert` is `true`. See [What the user sees](#what-the-user-sees). |
| `with_log_level(log)` | Feature `logging`. The menu of a later setup gets the action `log_level`, the last one, for a page where the user overrides the log level or sets it back (`logging::LogHandle::override_level`). |
| `with_texts(&catalog)` | Takes the texts of the pages from the catalog where it has their keys, and from the library otherwise. See [Texts and catalogs](#texts-and-catalogs). |

The fields of the library pages have the ids of the setups of existing drivers: `action` in the menu, `expert` for
the checkbox of the enhanced options, `device` on the device page, `address` on the search page, `choice` for the found devices, and `config` on the
backup page.

The backup is the list of devices as JSON, in the form the `DeviceStore` keeps them, in a text field to copy. A list
pasted back replaces all devices. A text that is not a list of devices, a device without an id, or an id twice is
refused on the same page, and nothing changes. The backup contains what the devices store, credentials included.

### `DeviceSetup`

The part of the setup that differs from driver to driver.

| Item | Kind | What it is |
|---|---|---|
| `type Device` | required | A configured device, as it is stored. Implements `config::DeviceConfig`: `Serialize`, `Deserialize`, `Clone`, `PartialEq`, an `id` and a `name`. |
| `type Found` | required | What `discover` knows of a device and `pair` needs. Often `Device` itself. |
| `const SETTINGS_PAGES` | optional | The names of the settings pages, in their order. Each name is given to `settings_form` and `apply_settings`, and the page has the id `settings.<name>`. Default: `["settings"]`. |
| `discover(&self, &Search)` | required, no page | The devices for what the user entered: the device at `Search::address`, or without one the devices in the network. Returns `Candidate`s. Nothing found, or an error of the kind `InvalidInput`, shows the search page again with the message; without a search page the setup fails as not found. Other errors end the setup. |
| `pair(&self, &mut SetupUi, Found)` | required, conversation | Sets the chosen device up and returns it as it is stored. A device that needs no pairing is returned at once. In a first setup or a reset, the configured devices are replaced only after the last step, so the running driver is still connected to them meanwhile: a device that accepts one connection only may need the driver to let go of it first. |
| `settings_form(&self, page, &Device, &SettingsContext)` | optional, declared page | The form of the settings page for the device, or `None` to skip it. `SettingsContext::is_new()` is `true` after the pairing and `false` from the menu; `SettingsContext::expert()` is `true` when the user chose the enhanced options. Without I/O. Default: `None` for every page, so no settings pages and no `configure`. |
| `apply_settings(&self, page, Device, &InputValues)` | optional, declared page | Returns the device with the values of the page. An error of the kind `InvalidInput`, also from `InputValues::parse`, shows the same page again with the message. Other errors end the setup. Default: the device unchanged. |
| `menu_actions(&self)` | optional | The driver's own entries in the menu, after those of the library. An id of the library (`add`, `configure`, `remove`, `reset`, `backup_restore`) is left out, with an error in the log. Default: none. |
| `action(&self, &mut SetupUi, action, Option<Device>)` | optional, conversation | Runs the own action with the id `action`. `device` is the device the user chose for an action made with `MenuAction::for_device`. Returns the device to store, or `None` to change nothing. Default: not supported. |

What a returned device does:

- **From `pair` and `apply_settings`:** it is stored at the end of the setup. When the user adds a device, an id of a
  configured device is refused as already configured. When the user configures a device, the device returned takes
  its place, also with another id, unless the id is of another configured device.
- **From `action` with a device:** it takes the place of the chosen device; an id of another configured device is
  refused. **Without a device:** it is added, or replaces the device with its id; with `single_device` it replaces the
  one device.

A device returned with the id of a configured one reaches the running driver as `DeviceChange::Updated`, with the
device as it was and as it is now. The device is stored as it is: what the running driver stored for it while the user
answered is overwritten.

A panic in a method is caught as one in a `SetupFlow`: the setup ends with an error the user sees. This needs
unwinding; built with `panic = "abort"`, the driver ends instead.

### `SettingsContext`

What a settings page is built for, given to `settings_form`.

| Method | Returns |
|---|---|
| `is_new()` | `true` after the pairing, `false` when the user configures the device from the menu. |
| `expert()` | Whether the user chose the enhanced options (`with_expert_options`). |
| `SettingsContext::new(is_new, expert)` | A context for a unit test of `settings_form`. |

### `Candidate`

`Candidate::new(id, label, found)`: a device that `discover` found. `id` is the id the device will have when it is
stored: it tells whether the device is configured already. `label` is the text the user chooses it by. `found` is given
to `pair`.

### `Search`

What the user entered on the search page, for `discover`.

| Method | Returns |
|---|---|
| `address()` | The address without spaces around it, or `None` if the user left it empty: then search the network. Always `None` without a search page. |
| `values()` | All values of the search page, those of `search_field` included, and of the first page. A value of the search page wins over one of the first page with the same id. |
| `discovery()` | `discovery::Discovery`, to search the network with mDNS. |
| `language()` | The language of the user, such as `en` or `de_CH`, if the Remote told it. |
| `expert()` | Whether the user chose the enhanced options (`with_expert_options`). |

### `SetupUi`

The pages of a conversation, in `pair` and `action`. It shows pages and does nothing else with the setup.

| Method | What it does |
|---|---|
| `ask(form)` | Shows a form and returns the values. |
| `ask_again(message)` | Shows the form of the last `ask` again, unchanged, with the message, and returns the new values. The Remote keeps what the user entered. Without an `ask` before it in the same conversation, the setup fails with `Other` and an error in the log. |
| `confirm(page)` | Shows a confirmation and returns when the user continues. To show it again with what went wrong, give it a `Confirmation::error`. A declined confirmation fails as aborted. |
| `wait_for(page, work)` | Shows a confirmation while the work runs, and returns the value of the work when it is done, without waiting for the user. The next page or the result replaces the page. If the user continues first, the work goes on. Declined or aborted: the work is dropped, and it fails as aborted. No time limit of its own; the setup timeout applies. |
| `answers()` | The values entered before the conversation: of the first page, the search page and the choice page; a later page wins for the same id. In an action, the values of the first page. |
| `expert()` | Whether the user chose the enhanced options (`with_expert_options`): the conversation may ask for more. |
| `discovery()` | `discovery::Discovery`, to find devices in the network. |
| `language()` | The language of the user, if the Remote told it. |
| `text(key)` | The text of a key of the catalog given with `with_texts`, or else of the library, in every language that has it. |
| `format(key, &args)` | The text of a key with the values of its parameters (`i18n::Args`). |

The questions fail as aborted when the setup is aborted, and are cancel safe as those of a `SetupContext`.

### `MenuAction`

| Constructor | An entry of the menu |
|---|---|
| `MenuAction::new(id, label)` | An action without a device, such as showing the information of a hub. `action` gets `None`. |
| `MenuAction::for_device(id, label)` | An action for a configured device, which the user chooses on the device page after the menu. Offered only when a device is configured. |

The id is the value of the field `action` of the menu, and is given to `DeviceSetup::action`.

### `SetupFlow` and `SetupContext`

A `SetupFlow` has one method, `run(&self, ctx: SetupContext)`. A function or closure
`Fn(SetupContext) -> impl Future<Output = Result<(), SetupError>>` is a flow; `DeviceSetupFlow` is one too.

| Method of `SetupContext` | What it does |
|---|---|
| `values()` | The values of the first page. |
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

### Forms and fields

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

### `Confirmation`

A page that asks the user to do something and continue.

| Method | What it does |
|---|---|
| `Confirmation::new(title)` | A confirmation page with a title. |
| `.message(text)` | The text below the title. Markdown is supported. |
| `.image(base64)` | An image below the message: a PNG or JPEG, base64 encoded, at most 32768 characters. A larger one is left out with a warning. |
| `.footer(text)` | The text below the message and the image. Markdown is supported. |
| `.error(message)` | Shows the page with an error that says what went wrong, to show it again. Works with `confirm` and `wait_for`. A Remote with an Integration API older than 0.19 gets the error at the top of the message. |
| `.id(id)` | Names the page in the log of the driver. Not sent to the Remote. |

### `InputValues`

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

### Errors

A `SetupError` has a kind (`SetupErrorKind`) and optionally a message for the user. `kind()` and `message()` read
them.

| Constructor | Kind | For |
|---|---|---|
| `SetupError::not_found(message)` | `NotFound` | The device or service could not be found. |
| `SetupError::connection_refused(message)` | `ConnectionRefused` | It was found but cannot be reached. |
| `SetupError::authorization(message)` | `AuthorizationError` | It rejected the credentials or the pairing. |
| `SetupError::timeout(message)` | `Timeout` | It did not answer in time. |
| `SetupError::invalid_input(message)` | `InvalidInput` | What the user entered cannot be used. In the standard flow it shows the search page or a settings page again; in a conversation or an own flow, use `ask_again` to let the user correct it. |
| `SetupError::already_configured()` | `AlreadyConfigured` | The device is configured already. |
| `SetupError::not_supported()` | `NotSupported` | The driver does not support what was asked for. |
| `SetupError::aborted()` | `Aborted` | The setup was aborted. The questions return it; return it with `?`. |
| `SetupError::other(message)` | `Other` | Anything else. An error of the library (`ucr_integration::Error`) converts into it, so `?` works on the handles. |

A message is a `Text`: a `&str` is English, `Text::en("…").with("de", "…")` has more languages, and a catalog gives
every language it has. A Remote with an Integration API older than 0.19 does not know `INVALID_INPUT`,
`ALREADY_CONFIGURED` and `NOT_SUPPORTED`: it gets `OTHER` with the message.

### Abort and timeout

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

### Texts and catalogs

Every title, label and message is a `Text`. The texts of a driver come from a catalog (`i18n::Catalog`), never from
code ([ADR 0009](../adr/0009-texts-come-from-catalogs-in-icu-messageformat.md)): one JSON document per language, named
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

### Testing a flow

- **Declared pages** are plain functions: call `settings_form` and `apply_settings` with values collected into
  `InputValues`, as the tests of [`setup_receiver`](../../crates/ucr-integration/examples/setup_receiver.rs) do.
- **The whole flow** runs against `RemoteSimulator` of the crate `ucr-integration-testing`, which plays the Remote. Start
  the driver with the flow on a free local port, connect the simulator, and send the messages of a setup.
  [`tests/device_setup.rs`](../../crates/ucr-integration/tests/device_setup.rs) tests the standard flow this way, and
  [`tests/setup.rs`](../../crates/ucr-integration/tests/setup.rs) own flows. Keep the store of the test in a directory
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
