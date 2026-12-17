# integration-rust-sdk Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased

_Changes in the next release_

### Added

- Artwork downloads ask well-known media servers for the image at the size the library needs: built-in size rules for
  Plex transcode URLs, Jellyfin and Emby image URLs, the size suffix of Google's image servers and YouTube `sddefault`
  thumbnails, on by default. A driver adds its own with `ArtworkConfig::size_rule` (a `SizeRule` or a closure) and turns
  the built-in ones off with `builtin_size_rules(false)`. The original URL is the fallback, and the image keeps its name
  (#180).
- Press-and-hold for the remote entity: `Remote::entity(..).with_press_and_hold()` (feature `stop_send`) gets a held
  button as one `RemoteCommand::Hold` and one `RemoteCommand::Release { reason: ReleaseReason }`, and a `stop_send`
  while nothing is held as `RemoteCommand::Stop`. The library answers the repeated requests of a held button, and ends
  a hold when the button is released, after 300 ms without a request, when the Remote is gone or in standby, when
  another command of the device arrives, when the entity is removed, and when the driver stops. The order of the
  commands of a device is kept: a hold owns its device until its release. The example `long_command` sends a held
  command until its release (#170).
- Artwork with the features `artwork` and `artwork-download`: `IntegrationHandle::artwork()` returns the
  `ArtworkStore`, which loads an image from bytes or a URL, scales it to the size the Remote shows, keeps it in a cache
  with a size limit and serves it on the port of the driver. `MediaPlayerUpdate::artwork` and `MediaItem::artwork`
  report it; each Remote gets a URL with the address it connected to. `defer` loads a thumbnail only when a Remote
  requests it, `for_player` shows the latest source of a player and drops late results, `scoped` and `clear` keep and
  remove the images of a device. `IntegrationBuilder::artwork` with `ArtworkConfig` sets base64 delivery, the base of
  the URLs, all sizes and the cache; `UC_ARTWORK_CACHE_SIZE_MB` and `UC_ARTWORK_BASE_URL` override it. A URL or data
  URI the driver sets with `image_url` or `thumbnail` is sent as before.
- `supervisor::RetryPolicy`: the retry policy of the `Supervisor`, to read, for a driver that runs its own connection
  state machine: `default()` with the supervisor's numbers (`initial`, `max`, `min_gap`, `stable_after`, `jitter`),
  `delay(failed, sample)` and `is_stable(uptime)`, without I/O. The `Supervisor` uses it itself (#169). `delay` takes
  a `sample` outside `0.0..1.0` as the nearest end and a `NaN` as `0.0`, instead of panicking (#178).
- `DeviceSetup::check_restore(&self, devices)`: the driver checks the devices of a backup before a restore of the
  standard setup flow replaces the configured devices, such as a credential that does not load. A refused backup
  shows the restore page again with the driver's message and changes nothing (#167).
- `DeviceSetup::attention(&self, device)`: a reason why a configured device needs the user, such as a TV that has to
  be paired again. The device page of the standard setup flow lists the device as `! <name> (<id>): <reason>` and
  preselects the first marked device for an own action for a device (#166).
- `logging::Filter`: log levels in the syntax of `RUST_LOG`, such as `info,my_driver=debug`. `LogHandle::set_filter`
  sets one while the driver runs, `override_filter` keeps it as an override in `log_level.json`, and
  `overridden_filter` returns it. A filter is laid over `RUST_LOG` by target: it replaces the default level if it has
  one and the levels of the targets it names; the other targets keep theirs. `set_level` and `override_level` are a
  filter of one level, as before.
- `LogHandle::with_driver_targets(targets)`: the override field, and with it the log level page of the standard setup
  flow, also offers debug and trace for these targets only. The choice is kept as `driver:debug` or `driver:trace`, so
  it applies to the targets of a later version too. The targets are shared by the clones of the handle.
  `driver_filter(level)` returns its filter. `LogHandle::offers` and `override_from_field` check and apply a value of
  the override field; the log level page of the standard flow shows itself again with an error for a value it didn't
  offer.
- `DeviceSetup::merge(&self, before, stored, edited)`: the standard setup flow stores a device in place of a stored
  one with its id through it, after the settings pages, an own action or the pairing of a configured device, as in a
  reset. It gets the device as it was when the setup took its copy, and as it is stored at that moment, so a driver
  keeps what it stored meanwhile, such as a new address, and can tell its changes from the setup's. By default the
  device of the setup, as before.
- `MediaPlayerCommand::from_name(name, params)`: the command with a name of the Integration API and its parameters, as
  the library reads a command of a Remote, for a driver that maps names of its own to commands.
- `name()` on every typed command, such as `MediaPlayerCommand` and `RemoteCommand`: the command id of the Integration
  API, for log lines and error texts; a simple command is its name. The name stays valid after the command is taken
  apart: `&'static str`, and for `MediaPlayerCommand` a `Cow<'static, str>` that copies only a simple command's name.
- `ShutdownSignal`: catches Ctrl-C and SIGTERM from its creation on, for `Integration::run_until`. A driver with a long
  start creates it first in `main`, so a stop signal during the start ends it cleanly as well; the template does so.
  `run_until_shutdown` catches the signals only from its call on.
- The rustdoc of `RemoteCommand::SendSequence` says that `repeat` repeats the whole sequence, not each command:
  `[A, B]` with `repeat: 2` is `A B A B`. The example `long_command` repeated each command and now repeats the
  sequence.
- For the tests of a command handler, with the feature `testing`: `EntityHandle::for_test(id)` returns a handle of no
  running driver and the `ReportedUpdates` of it. `CommandError::status` is public, and `Entity::definition()` returns
  the definition as a Remote receives it.
- The advanced setup of the standard setup flow: the checkbox `uc.expert` on the intro page (`DeviceSetupFlow::advanced_field`
  gives it, or `driver.json` has it) chooses it. A first setup then shows the advanced page with the mode `search`,
  `address` (unless `without_address_entry`) or `restore`; the menu of a later setup adds `backup`, `restore`,
  `log_level` and the own actions made with `MenuAction::advanced()`. The driver shows more where
  `SettingsContext::expert`, `SearchContext::expert`, `SetupUi::expert` or `Search::expert` is `true`.
  `DeviceSetup::settings_form` takes a `SettingsContext` with `is_new` and `expert` instead of `is_new: bool`.
- `DeviceSetup::search_form(&SearchContext)`: a page of the driver before the search, for what the search needs, such
  as an account. Its values reach `discover`; a rejection shows it again with the message.
  `SearchContext::address_page` tells whether the fields are for the address page of the advanced setup.
- The guide has a chapter "The pages of a setup" with a picture of the pages of each path and who makes them.
- `DeviceConfig::matches(id)`, by default `self.id() == id`: a device with several ids, or whose id changes with a
  firmware update, knows each of them. When the standard setup flow adds a device, it leaves out found devices that
  match a configured one, and refuses a paired one with an error that names the configured device.
  `DeviceStore::matching` finds the configured device for an id.
- `MediaPlayerUpdate::position_at(seconds, SystemTime)` sets the position with the time it was measured, to restart
  the count at the same position without formatting an ISO 8601 time. The docs of `position` say that the added time
  comes from the clock of the driver's host. The porting guide names every case in which `Wanted::woken` fires.
- For the tests of a driver: the feature `testing` adds `setup::SetupScript`, a setup without a Remote whose pages are
  answered from a script and recorded (`ShownPage`). It gives the `SetupUi` for `pair` and `action`, the `Search` for
  `discover` (`search` for the normal path, `address_search` for the address page), and a `SetupContext` for an own
  flow. `RemoteSimulator::start_setup` runs a whole setup through a
  `SetupSession`: `next`, `expect_page`, `expect_result`, `answer`, `confirm`, `decline` and `abort`.
- A cookbook as an mdbook (`docs/book`), published on GitHub Pages at
  <https://unfoldedcircle.github.io/integration-rust-sdk/>: a quick start, chapters on entities, devices and their
  connections, media players and voice assistants, the setup guide, the porting guide, testing a driver with a
  `SetupScript` or `RemoteSimulator`, logging and debugging, and packaging and running a driver. The setup and porting guides moved from `docs/` into it.
- `SetupContext::wait_for` shows a confirmation page while the flow works and moves on by itself when the work is
  done. `Confirmation::error` shows a confirmation page again with an error. `Form::id` and `Confirmation::id` name a
  page in the log.
- A guide for writing the setup of a driver (`docs/guide/setup-flow.md`) and the examples `setup_tv`, `setup_media`,
  `setup_hub` and `setup_receiver`, one per part of the standard setup flow; the example `setup` shows `wait_for`.
- `InputValues` can be collected from pairs of field id and value, to test a driver's `apply_settings` with values.
- `SetupContext::abort_signal()` returns an `AbortSignal`, which waits for or checks the abort of the setup while the
  context is lent to another call, such as a pairing; `SetupContext::is_aborted()`. The docs of `SetupContext` say
  how its questions are cancel safe, and when a late answer can still count for the next page.
- A setup page, and the result of a setup, wait until 100 ms after the user's last answer for a Remote with core older
  than 0.88.2 and firmware older than 2.15.0, whose web configurator can miss a page that comes at once. The
  simulator reports core `0.88.2` and firmware `2.15.0`, and `RemoteSimulatorBuilder::core_version` and `os_version`
  set others.
- A cargo-generate template for a new driver (`template/`), with `package.sh`, which builds the static aarch64 binary
  with cross and packs the archive that installs the driver on the Remote, and a GitHub workflow that attaches it to
  a release. The workflow installs a fixed version of cross.
- A level the user chooses overrides the default log level (from the code, `UC_LOG_LEVEL` or info) until it is set
  back, also after a restart: `LogHandle::override_level`, `override_field` and `override_from_field`.
  `DeviceSetupFlow::with_log_level` offers it as the last action of the menu of a later setup, `log_level`.
- `logging::init` and `init_with_level` read `RUST_LOG`: its level is the default level, before the level from the code
  and `UC_LOG_LEVEL`, and its levels per target, such as `mdns_sd=trace`, apply in addition, also when the level
  changes. Span and field filters are not supported; a value that cannot be read is ignored with a warning.
- The log output of `logging::init` lets the records of the mDNS crate `mdns_sd` through only from info, also when
  the driver logs at debug or trace: below info it floods the log. `RUST_LOG` with a level for `mdns_sd` changes it.
- The examples `minimal`, `setup` and `switch` log at info by default, as the others do; `UC_LOG_LEVEL=debug` or
  `RUST_LOG` raises the level.
- The menu of the advanced setup of `DeviceSetupFlow` offers `backup`, the configured devices as JSON text to copy, and
  `restore`, where a backup pasted replaces them. A text that is not a backup, or one with a device without an id, is
  refused and changes nothing. `DeviceStore::replace` sets all devices at once.
- A guide for porting a driver from the Python or Node.js library (`docs/porting.md`), and the example `long_command`
  for a command that takes longer than its deadline. The handler traits say how a panic is handled, `DeviceHandle`
  that `Connecting` is optional, and the simulator how to test a timeout with Tokio's paused clock.
- `RemoteSimulator::expect` is public, to wait for any message a test describes, and `expect_response` waits for the
  response to a request sent with `send_request`.
- `Entity<Sensor>::with_custom_label` sets the label of the value in a sensor widget.
- `VoiceSession::aborted()` waits until the session is aborted, as `SetupContext::aborted()` does for a setup.
- Media player: setters for the image in three sizes, the play media actions, the search media classes and the stable
  id support (`with_stable_ids`). `Paging::new`, `BrowseRequest::new` and `SearchRequest::new` let a driver test its
  `MediaBrowser`. `ButtonState::Unknown`. `MediaPlayerUpdate::clear_media` clears everything that describes the media
  (position and its time, duration, titles, id, type and images) with `null`; `clear_position` and `clear_duration`
  clear one part.
- `ucr-integration`: the WebSocket server of a driver (`Integration`, `IntegrationBuilder`, `IntegrationHandle`).
  It serves several Remotes, detects idle connections, bounds message sizes and queues, and shuts down gracefully.
  At most 10 connections are open at once, those in their handshake included (`IntegrationBuilder::max_connections`);
  one over the limit is closed at once, with a warning.
- Authentication of Remotes with a token, in the `auth-token` header or with an `auth` message.
- Driver metadata from `driver.json` or built in code (`DriverMetadata`, `Developer`, `Text`), answered to
  `get_driver_metadata` and `get_driver_version`.
- The device state of the driver (`DeviceState`), sent to the Remotes when it changes and on request. It is
  `CONNECTED` unless the driver sets another state with `IntegrationHandle::set_device_state`.
- Message tracing on the log target `ucr_integration::msg` with secrets redacted (`MessageTracing`).
- Entities (`ucr_integration::entity`): a driver adds, redefines and removes entities at any time with
  `IntegrationHandle::add_entity` and `EntityHandle`. The library keeps their attributes, sends only changes to the
  Remotes that subscribed, and sends a Remote what it missed during standby.
- Entity commands arrive typed at a `CommandHandler`, in order per entity, with a deadline
  (`IntegrationBuilder::command_timeout`); errors and panics of a handler become error responses (`CommandError`),
  500 with the error code `INTERNAL_ERROR` as in the UC API model. The deadline counts from the arrival of the
  command, the time it waits behind other commands included; a command whose time ran out while it waited is answered
  as timed out and not run. An error answer of a handler is logged with the entity and the command: a failure as a
  warning, any other answer at debug level.
- Entity kinds `Switch` and `Button`, and `Raw` for every other entity type.
- Devices (`IntegrationHandle::add_device`, `DeviceHandle`, `DeviceConnection`): entities can belong to a device.
  While a device is connecting or unreachable its entities are shown as unavailable and their attributes are kept,
  the connection of a device does not change the device state of the driver, and commands of a device run in order.
- `DeviceHandle::wanted` tells a driver whether a Remote that is awake uses a device, so that it can connect on demand.
- Setup flows (`ucr_integration::setup`, `IntegrationBuilder::setup`): the setup of a driver is one asynchronous
  function that asks the user with `SetupContext::ask`, `ask_again` and `confirm` and returns the result. Pages are
  built with `Form`, `Field` and `Confirmation`; `DriverMetadata::with_setup_form` sets the first page.
- The library sends progress to the Remote while a setup flow works, ends the flow when the setup is aborted, and
  sends errors (`SetupError`) in a form that Remotes before API 0.19 understand as well.
- Settings from the environment: `IntegrationBuilder::bind` takes the listening address
  (`UC_INTEGRATION_INTERFACE`, `UC_INTEGRATION_HTTP_PORT`), message tracing (`UC_API_MSG_TRACING`) and mDNS
  (`UC_DISABLE_MDNS_PUBLISH`, `UC_MDNS_LOCAL_HOSTNAME`) from the environment unless they are set in code.
- `Integration::run_until_shutdown` serves Remotes until Ctrl-C or SIGTERM.
- `ucr_integration::config`: `ConfigStore` keeps a serializable value as a JSON file that is replaced atomically;
  `config_dir` and `data_dir` are the directories the Remote gives a driver.
- mDNS advertisement as `_uc-integration._tcp` while the driver runs (feature `mdns`, default;
  `IntegrationBuilder::mdns`).
- `ucr_integration::logging` (feature `logging`, default): `init` sets up log output with priority prefixes for the
  systemd journal or with time and level for a terminal; `LogHandle` changes the level while the driver runs.
- Voice assistants (`ucr_integration::voice`, `entity::VoiceAssistant`, `IntegrationHandle::add_voice_assistant`):
  a `VoiceHandler` is called per voice command with a `VoiceSession`, reads the audio with `next_chunk` and reports
  the transcript, the text response and the speech response. The library acknowledges `voice_start`, decodes the
  binary protobuf frames, checks the audio format, bounds the waiting audio and the duration of a session, and sends
  the `ready`, `finished` and `error` events.
- Entity kinds `Light`, `Sensor`, `Cover`, `Climate`, `Select` and `Number` with typed features, options, updates
  and commands. The library checks the type and range of command parameters and answers invalid ones itself.
  `NoCommands` is the handler for entities without commands. A cover has the device classes of the Integration API,
  `door`, `gate` and `window` included.
- Entity kind `MediaPlayer` with all features, attributes and commands of the Integration API; commands of the
  `simple_commands` option reach the handler as `MediaPlayerCommand::Simple`.
- Media browsing and search (`ucr_integration::media`, `IntegrationHandle::add_media_player`): a `MediaBrowser`
  answers `browse_media` and `search_media`; the library applies the paging defaults, bounds the requests in number
  and time, and builds the responses with their pagination.
- Entity kinds `Remote` and `IrEmitter`: commands arrive with their repeat count, delay, hold time, port and format,
  with the defaults of the Integration API applied.
- `ucr_integration::entity::ui`: typed builders for the button mapping and the user interface pages of a remote
  entity (`ButtonMapping`, `UiCommand`, `UserInterface`, `Page`, `Item`, `Toggle`, `Background`), which can also be
  read from JSON. The library checks them and the simple commands when the entity is added or redefined: unknown
  commands, items outside the grid or on top of each other and similar mistakes are reported as
  `Error::InvalidEntity`.
- Secure WebSocket (feature `tls`, not a default feature): `IntegrationBuilder::listen_tls` serves `wss` on a second
  address next to plain WebSocket, `listen_tls_only` serves it alone. `TlsConfig` takes the certificate and key as
  PEM or a `rustls::ServerConfig`; the driver installs the rustls `CryptoProvider`. The mDNS advertisement names the
  secure listener with `wss_port` or `wss`.
- Device discovery (`ucr_integration::discovery`, `IntegrationHandle::discovery`, `SetupContext::discovery`): a
  driver looks for mDNS services with an `MdnsQuery` (service type, patterns for name and properties) once with
  `Discovery::find` or continuously with `Discovery::browse`. Who discovers is an `MdnsProvider`: `AvahiBrowse` uses
  the avahi daemon of the machine through the `avahi-browse` tool and is tried first, `InProcessMdns` (feature
  `mdns`) is used where that does not work, and `IntegrationBuilder::mdns_discovery` sets another one.
- `ucr_integration::supervisor`: a `Supervisor` keeps a device connected while a Remote uses it. The driver writes
  one function per connection, which gets a `Link`; the supervisor reports each phase of the connection of the device
  (connecting, connected, unreachable, disconnected), tries again with a growing delay while the device cannot be
  reached, at once when a Remote wakes up or with `SupervisorHandle::retry`, and stops trying after refused
  credentials (`ConnectError::Unauthorized`). The entities of the device are unavailable while it connects. A wake
  starts the delays over also when it comes after a delay ended while no Remote used the device. A delay counts from
  the start of an attempt that did not connect, and at least 50 ms pass between two attempts
  (`Supervisor::backoff` takes no shorter delay). A `retry` while an attempt runs makes the attempt after it at once.
  A connect function that has not reported the connection up is ended at once when the device is not needed anymore,
  without the grace time.
- `Wanted::woken` tells each time a Remote starts to use a device, also while the device is wanted already, and when a
  Remote that uses it sends `connect` again. The first `connect` of a session, which follows the subscription, is no
  second wake. Whether a device is wanted and its wakes change in one step.
- A new `media_position` of a media player without `media_position_updated_at` is sent with the time the library
  received it, so that a Remote that asks later or wakes up counts on from that time; so is the same position with a
  new state, so that a player that resumes where it paused counts from the resume. `media_position` and
  `media_position_updated_at` are always sent together, as the driver reported them.
- `ucr_integration::i18n`: a `Catalog` gives texts in every language from one JSON document per language
  (`en_US.json`, `de_DE.json`), the form translation services exchange. Values are ICU MessageFormat, with `{name}`
  parameters (`Args`) and plurals by the rules of each language. `Catalog::from_dir` reads a directory, so a language
  is added with a file; `Catalog::library` has the texts of the library itself, and `Catalog::over` lets a driver
  change single ones.
- The messages the library adds to a setup (a missing or invalid value, a flow that failed unexpectedly) come from
  its catalog.
- The catalog of the library has the 15 languages of the Remote and the web configurator: Danish, Dutch, English,
  Finnish, French, German, Swiss German, Hungarian, Italian, Norwegian, Polish, Portuguese, Slovak, Spanish and
  Swedish.
- `ucr_integration::config`: `DeviceStore` keeps the list of configured devices (`DeviceConfig`) in a file, and
  `DeviceStore::changes` tells the running driver which devices were added, changed and removed, starting with the
  stored ones. A change whose write has started completes even if its caller is dropped. `DeviceChange::Updated` has
  the device as it was and as it is now (`old`, `new`), so a driver sees what changed. `DeviceStore::update` changes
  one device in place, on the device as it is stored, so a running driver does not write back an older copy over a
  change of the setup. A second device with the same id is left out with a warning.
- `ucr_integration::setup`: `DeviceSetupFlow` is the standard setup flow of a driver with several devices, a state
  machine of named steps that are logged at debug level and give their page an id. The driver implements
  `DeviceSetup`: `discover` finds the devices for a `Search`, `pair` pairs the chosen one through a `SetupUi`, which
  shows pages and nothing else, and optionally declares settings pages (`SETTINGS_PAGES`, `settings_form`,
  `apply_settings`), shown after pairing and for `configure`, and its own menu entries (`menu_actions`, `action`,
  `MenuAction`). The flow provides the menu to add, configure, remove and reset devices, with `configure` selected, or
  `add` when no device can be configured, and a device page that asks for the device of an action for a device,
  skipped when there is one device; the search of the network, with a page that says how to make the device findable
  when nothing is found, the choice among found devices (`Candidate`) and the check for devices that are configured
  already. A first setup and `reset` replace the stored devices only at the end, and a device that the driver pairs
  or changes into the id of another configured device is refused. The options `choice_field`, `select_many` and
  `single_device` adapt the pages. Its texts come from the catalog of the library, and `DeviceSetupFlow::with_texts` changes single ones.
- `SetupContext::aborted` resolves when the setup is aborted, for a flow that waits on something other than a
  question.
- `LogHandle::level_field` is a dropdown for a setup page with the log levels; `logging::Level` is written as and
  read from its name, so the answer converts with `InputValues::parse`.
- Entity kind `Webview` with typed options: the page, credentials (`WebviewAuth`), a certificate exception, cookies
  (`WebviewCookie`), zoom, background colour, user agent (`WebviewUserAgent`), navigation controls, reload interval,
  device state API and button actions (`WebviewButtonAction`, `WebviewFunction`, `WebviewKey`). The library checks
  the options when the entity is added or redefined and reports what a Remote would refuse as `Error::InvalidEntity`.
  The credentials and cookie values of a web view are replaced in traced messages.
- Feature `journald` (not a default feature): `logging::init` sends records to the systemd journal over its socket
  when the output of the process is connected to the journal and the journal can be reached. Records keep their
  fields and a message of several lines stays one entry. Otherwise the output is as without the feature.
- `SetupContext::integration` gives a setup flow the `IntegrationHandle`, so it can add the devices and entities it
  set up.
- A setup ends after a setup timeout, if one is set, with the error `TIMEOUT` at the Remote; the flow is ended as on
  an abort. `IntegrationBuilder::setup_timeout` or `UC_SETUP_TIMEOUT` (seconds, `0` for none) sets it.
- `ucr-integration-testing`: `RemoteSimulator`, a simulated Remote for testing a driver without a device.
  `RemoteSimulatorBuilder::api_version` sets the API version it reports.
  `voice_begin`, `voice_data` and `voice_end` send the binary frames of a voice command.

### Changed

- The note of the backup page of the standard setup flow (`setup.devices.backup.note`) says, in every language, that
  the text can contain credentials, such as passwords or pairing keys, and is to be kept private (#168).
- The journal priorities of `logging::init` are one higher from info on: info is 5 (notice), debug and trace 6
  (informational), with a prefix and with the feature `journald`. The journal of the Remote does not store priority 7,
  so debug lines were missing from the log export. A workaround until the Remote stores the debug level of drivers
  (#160).
- **BREAKING:** `logging::parse_override` is replaced by `LogHandle::offers` and `LogHandle::override_from_field`,
  which know the driver items and check that a value was offered. An override kept as a level name is read as before.
- The standard setup flow searches the network without showing an address field: the address, the backup, the
  restore and the log level are in the advanced setup, which the checkbox `uc.expert` on the intro page chooses. For
  drivers on `main`: `search_field` is replaced by `DeviceSetup::search_form`, `without_search_page` by
  `without_address_entry`, `with_expert_options` by the checkbox on the intro page, `backup_restore` by `backup` and
  `restore`; `restore_field`, the `setup_mode` dropdown and `SetupFlow::first_page_fields` are gone.
  `SetupFlow::intro_fields` returns a `Vec<String>`, so a flow that wraps another can add its own ids.
- The fields of the standard setup flow have ids with the prefix `uc.`, such as `uc.address`, `uc.action` and
  `uc.choice`, in `setup::field_ids`: a field of the driver with the same id, such as a note `info` on the
  pre-search page, is no longer left out of the address page. A field of the driver whose id starts with `uc.` is
  left out, with an error in the log. Tests that answer the library's pages use the new ids.
- `run_until_shutdown`: a second Ctrl-C or SIGTERM while the driver shuts down ends the process at once, with exit code
  130 or 143. Before, tokio kept the signal handler, and a shutdown that hung needed `kill -9`.
- `logging::init`: an empty `RUST_LOG` counts as not set, and empty entries, such as the one after `info,`, are left
  out. Both set the level error before. In the line format for the journal, a message with line breaks stays on one
  line, with spaces in place of the breaks, so the journal keeps it as one entry with its priority.
- The standard setup flow shows the device page for `remove` also when one device is configured, so the user confirms
  the removal instead of losing the device at once.
- A dropdown of a setup page without a selected item is sent with its first item as the value, so every UI shows an
  item selected.
- An entity without a state is sent with `state: UNKNOWN` after a standby and on a new subscription, as after a change
  of its device's connection. A Remote kept showing it as unavailable when its device came back while the Remote was in
  standby or not subscribed. A new subscription to such an entity now sends an `entity_change`; before, it sent none.
- The manifest of the driver template is `template/Cargo.toml.liquid`. A driver that uses the library as a git
  dependency no longer gets the error ``invalid character `{` in package name`` from the template in each build;
  cargo-generate drops the suffix.
- `add_voice_assistant` checks the definition as `add_entity` does: an audio configuration with other than 1 or 2
  channels, an unknown sample rate or a profile name of the wrong length fails with `Error::InvalidEntity`. Before, it
  was accepted.
- The docs of the media position follow the rules of Integration API 0.21.1: when to send a new position, an update
  every 10 to 60 seconds against drift, a time on the clock of the driver's host (convert a device's own time, don't
  forward it), no new time without a new reading, and no estimated time.
- A driver version may have up to 40 characters, so a local build with a version from `git describe` starts; it was
  20. A version over 20 characters logs a warning at `bind`, since the `driver.json` of an install archive allows only
  20, and the template's `package.sh` refuses to pack it.
- `Supervisor`: after a stable connection that ends, the next attempt also waits at least 50 ms. With
  `stable_after(Duration::ZERO)`, a connect function that returns at once was called again without a pause.
- `DeviceStore`: a write that fails after its caller stopped waiting, for example in an aborted setup, is logged as
  an error. Before, nobody learned of it.
- A setup has no timeout by default; it was 5 minutes. The UI of the Remote has its own timeout, which depends on
  the power supply and is unlimited while the Remote charges, and the library's timeout ended setups that the UI
  still showed. `IntegrationBuilder::setup_timeout` or `UC_SETUP_TIMEOUT` sets one.
- A device that connects keeps the states of its entities, unless it was unreachable before: a subscription or a
  wake-up sent `UNAVAILABLE` and the state again within a millisecond for a device that connects at once, and a
  Remote could keep the `UNAVAILABLE`. An unreachable device still makes its entities unavailable.
- A driver with a setup flow and without an intro page (`setup_data_schema`) does not use the flow and logs a
  warning: the Integration API sets such a driver up without a setup. A standard flow whose intro page lacks the
  checkbox `uc.expert` logs a warning that names the missing field. The template's `driver.json` has an intro page with it, and
  `package.sh` warns about a `driver.json` without one. The rustdoc of `DriverMetadata::with_setup_form` says to keep
  that page static and to give it in `driver.json`, which the Remote reads at the installation.
- The examples listen on ports of their own, 9091 to 9100, so that several can be configured on one Remote, and
  their intro page says what they do.
- `UC_SETUP_TIMEOUT` overrides the setup timeout set with `IntegrationBuilder::setup_timeout`. Before, the value of the code won, and the variable could not change it.
- Message tracing also hides secrets and shortens long strings next to the `cookies` of a web view: before, only
  the value of each cookie was hidden.
- A driver whose `run` future is dropped still withdraws its mDNS advertisement, and the mDNS daemon thread stops.
  When a task of the driver ends unexpectedly, the log says which one and whether it panicked; so does a panic of
  the other task while it closes.
- `ConfigError::Format` has the `line` and `column` of the problem instead of the `serde_json` error, whose message
  quotes the content, such as a token. A value that cannot be written as JSON is `ConfigError::Unwritable` with the
  reason; it comes from the type of the value, not from a file. A store succeeds once the new content has replaced the file, even if the
  directory cannot be synced afterwards. A leftover temporary file of an interrupted store is replaced, so the stored
  file always has mode `0600` on Unix.
- Uses `uc_api` 0.24.0. Setup answers are read with its `IntegrationSetup`, which now ignores fields it does not know.
  `NumberField::steps` takes any number, so that a setup field can step by `0.5`.
- Implements Integration API 0.20.1 (`INTEGRATION_API_VERSION`).
- `ClimateCommand::HvacMode` is a struct variant with the optional target `temperature` a Remote may send with
  `HEAT` or `COOL`. Handlers match `HvacMode { mode, .. }`.
- Remote commands keep to the limits of the remote entity documentation: `repeat` up to 100, `delay` and `hold` up to
  10 seconds. A Remote's command with a larger value runs with the limit and a warning, however large the value, also
  beyond the range of an integer or written as a float; buttons and pages of the driver with a larger value are
  refused. An IR emitter takes `repeat` 0 as 1 and a `repeat` over 100 as 100 with a warning, as a remote does.
- The `limit` of the pagination of a browse or search answer is the number of items it returns, as the Integration
  API defines, not the requested page size.
- A setup flow that gives up a question, for example with a timeout, gets the answer to its next question; a late
  answer to the question it gave up is dropped.
- A second `voice_start` of the same Remote for an entity ends the running session and starts the new one, with a
  warning in the log. Another Remote still gets 503 while a session runs.
- A browse or search request for more than 100 items a page gets 100 instead of an error. Children of children and
  of search results are left out with a warning: the Integration API allows one level. Media items are sent in the
  shape the Integration API defines: an item without a title or with an id over 255 characters is left out, texts
  over 255 characters are cut, a class or type over 255 characters or a thumbnail over 32768 is left out, all with a
  warning; a browsed item that cannot be sent fails the request. An answer has at most the items of the requested
  page.
- `RemoteCommand::Send` and `SendSequence` have `delay: Option<Duration>`: without a delay from the Remote the
  driver picks one, as the Integration API asks. `repeat: 0` is accepted and taken as 1, and the check of buttons and
  pages uses the same limits as the command parser.
- `CommandError::Conflict` answers a command with 409, for example an IR emitter asked to send another code.
- Voice audio without channels, or with 0, has one channel, the documented default. Voice audio announced in another
  format than PCM ends the session as audio not in the announced format, instead of reaching the handler as PCM.
- What a newer Remote adds does not break a message: an unknown `cat` or other field of a message, an extra field of a
  setup answer and `entity_ids: null` are accepted. A binary message the library does not know is ignored; a binary
  frame that is not protobuf counts as malformed but is not answered with a JSON `result`. A voice frame, as a
  well-formed message, resets the count of malformed messages in a row.
- `IntegrationBuilder::bind` rejects settings that would fail in every connection (`Error::InvalidSetting`): a
  heartbeat interval of zero or over a day, a timeout shorter than the interval, a largest message size, a largest
  number of connections or a command timeout of zero. It also rejects metadata with an empty version or a language key that is not a valid language code.
  Valid keys are two lowercase letters with an optional region, such as `en` or `de_CH`. Metadata over the lengths of
  the Integration API (`version`, `min_core_api`, `icon`, `home_page`, the developer's `name`, `url` and `email`) and a
  `release_date` that is not `YYYY-MM-DD` are rejected as well.
- Entities are checked against the option rules of the entity documentation when they are added: steps, decimals,
  simple command names, and numbers that are not finite. An update leaves out a number that is not finite, with a
  warning, instead of sending `null`. IR emitter ports have ids of 1 to 32 and names of 1 to 50 characters; a voice
  assistant has 1 or 2 channels, a sample rate of the Integration API and profile names of 1 to 50 characters. A
  simple command name has up to 60 characters; one over the 20 the Integration API states is taken with a warning.
- A setup page is sent even with a number or an image it cannot carry: the value is left out or limited, with a
  warning; a number value that cannot be sent is 0, or the nearest limit when 0 is out of the range. A mDNS TXT value over 255 bytes is cut instead of stopping the advertisement.
- `driver_version.name` is the name of the driver (in English, or else another language), not its id.
- A connection whose task panics is forgotten by the engine. An idle connection is closed when the timeout is over,
  not at the next ping.
- The minimum supported Rust version is 1.92 (was 1.88), which the message formatter of the new translation
  catalogs needs.
- A setup flow starts only after the flow of the setup before it has returned. A setup started over while an aborted
  flow still ran could run two flows at once.
- Message tracing replaces the values of text, text area and password fields of a setup page, as it does for the
  values the user sends back.
- Adding an entity to a device a second time fails without touching the existing entity; its commands reached a
  cancelled handler and were answered 404.
- A command handler can add any number of entities to its own device; with more than 8 it waited for itself until
  the command timed out.
- Commands that wait for a removed entity are answered 404 also when an entity with the same id was added since,
  instead of reaching the new handler.
- A `DeviceHandle` of a removed device adds no entities (`Error::UnknownDevice`), changes no connection and removes
  nothing, also when a device with the same id was added since, and also when the device is removed while an add is
  on its way. An `EntityHandle` of a removed entity updates, redefines and removes nothing in the same case.
- A Remote ends its standby also with `connect` or any request, not only with `exit_standby`. A Remote that never sent
  `exit_standby` received no events again on that connection.
- `subscribe_events` is followed by an `entity_change` with the current attributes of each entity the Remote was not
  subscribed to before, once the Remote requested the entity states in the session. Before that, the response to
  `get_entity_states` brings them: a Remote that subscribes to all entities at the start of a session and then reads
  them got every state twice, which overloaded it.
- Entity states and `entity_change` events leave out entity types the Remote did not report as supported.
- A change of a sensor's unit is sent with its value; the unit alone is not valid for a Remote.
- The queue of messages to a Remote counts the steps of the library, not single messages. The end of standby with
  more than 256 changed entities, or a device with more than 256 entities that changed its connection, closed the
  connection of a Remote that read normally.

---
