# Writing the setup of a driver

This guide is for developers who write the setup of a driver with `ucr-integration`. It explains how a setup runs on
the Remote, the two ways to write one, and walks through the examples. The [reference](reference.md) lists every part of
the setup API. The types are in `ucr_integration::setup` unless the text says otherwise; their documentation is in the
crate (`cargo doc --open -p ucr-integration`).

The code excerpts are copied from the [examples](https://github.com/unfoldedcircle/integration-rust-sdk/tree/main/crates/ucr-integration/examples). The examples are the source:
they compile, run and are kept up to date with the library.

- [How a setup runs on the Remote](#how-a-setup-runs-on-the-remote)
- [Two ways to write a setup](#two-ways-to-write-a-setup)
- [The pages of a setup](pages.md)
- [The standard flow](standard-flow.md)
- [The examples](examples.md)
- [Feature and example](examples.md#feature-and-example)
- [Reference](reference.md)

## How a setup runs on the Remote

1. **The intro page** is `setup_data_schema` in `driver.json`. The Remote reads it when it installs the driver, shows
   it before the driver is involved, and keeps it until the version of the driver changes. Make it a static page that
   says what the driver does and what the user needs for the setup. A driver without it has no setup: its setup flow
   is not used, and it logs a warning. See [The intro page](pages.md#the-intro-page).
2. **The user starts the setup.** The Remote sends the values of the intro page, whether the driver is set up already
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
device, belongs in a value that ends it when it is dropped. See [Abort and timeout](reference.md#abort-and-timeout).

**One setup at a time.** While a setup runs, another Remote that starts one gets `SERVICE_UNAVAILABLE`. A new setup of
the same Remote aborts the old one, and starts after the old flow has returned.

## Two ways to write a setup

| The driver has | Use | The driver writes |
|---|---|---|
| Devices that are found, paired, configured and stored: TVs, players, hubs, receivers, also one device or an account | the standard flow: `DeviceSetupFlow` with a `DeviceSetup` | how a device is found (`discover`), paired (`pair`) and configured (settings pages), and its own menu entries |
| A setup that fits no such outline | an own flow: a `SetupFlow`, often an `async fn` that takes a `SetupContext` | the whole conversation, top to bottom |

Both are given to `IntegrationBuilder::setup`. The standard flow is an own flow too: `DeviceSetupFlow` implements
`SetupFlow`. [ADR 0006](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/docs/adr/0006-a-setup-flow-is-one-asynchronous-function.md) explains the decision.

Start with the standard flow. It has the menu of a later setup, the search, the choice of a device, the advanced setup
with the address, the backup and the restore, and the storage, in every language of the library, and the driver cannot
get them wrong. [The pages of a setup](pages.md) shows them.
