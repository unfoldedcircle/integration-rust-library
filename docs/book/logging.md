# Logging and debugging

The library logs through [`tracing`](https://docs.rs/tracing). Where the records go is up to the driver. The module
`logging` gives a driver an output that fits both places it runs: a terminal, and the systemd journal on the Remote.

## Setting up logging

Call `logging::init` once, at the start of `main`:

```rust
let log = ucr_integration::logging::init();
tracing::info!("the driver starts");
```

It installs the output of the process and returns a `LogHandle`, which changes the level later. It panics if the
process has a log output already, from `logging::init` or from `tracing` or `log`.

The output also takes the records of libraries that use the `log` facade. They appear in the same lines, in the same
format.

`logging` is a feature of the crate, on by default:

| Feature | Default | What it adds |
|---|---|---|
| `logging` | yes | the module `logging`: `init`, `LogHandle`, and `DeviceSetupFlow::with_log_level` |
| `journald` | no | `logging::init` sends records to the journal over its socket when it can; turns on `logging` |

**Your own output.** Without the feature `logging`, the library still logs through `tracing`, and the driver installs
a subscriber of its own. The bridge for the `log` facade is then part of that setup too. Turn the default features off
and keep the others you need:

```toml
[dependencies]
ucr-integration = { git = "https://github.com/unfoldedcircle/integration-rust-sdk", default-features = false, features = ["mdns"] }
```

Without the feature there is no `LogHandle`, so the standard setup has no log level page.

## Levels

A level lets through its own records and everything more severe:

| Level | What it is for |
|---|---|
| `error` | failures only |
| `warn` | what may need attention |
| `info` | what a driver normally reports: connections, setups, state changes |
| `debug` | details for finding errors, including traced messages |
| `trace` | everything |

The default level is the first of these that is set:

| Source | Example |
|---|---|
| the level in `RUST_LOG` | `RUST_LOG=debug` |
| the level given in code | `logging::init_with_level(Level::Debug)` |
| the environment variable `UC_LOG_LEVEL` | `UC_LOG_LEVEL=debug` |
| none of them | `info` |

A level the user chose as an override wins over the default. See [Changing the level at
runtime](#changing-the-level-at-runtime).

`UC_LOG_LEVEL` takes `trace`, `debug`, `info`, `warn` (or `warning`) and `error`, in any case. A value that is not a
level is ignored, and the default is info.

**`RUST_LOG`** works as usual, with one limit: it is read as a level and `target=level` entries, separated by commas.
The span and field filters of `EnvFilter` aren't supported. Empty entries, such as the one after `info,`, are left out,
and an empty `RUST_LOG` counts as not set. A value that can't be read, such as an unknown level, is ignored with a
warning.

```shell
RUST_LOG=debug,mdns_sd=trace cargo run
```

Its level, `debug` here, is the default. Its levels per target, `mdns_sd=trace` here, apply in addition. They stay when
the level changes while the driver runs.

**The quiet mDNS crate.** The mDNS crate `mdns_sd` floods the output below info. So its records only come through from
info, whatever the level of the driver, also when the level changes. To see them, name the crate in `RUST_LOG`:

```shell
RUST_LOG=info,mdns_sd=debug cargo run
```

## Logs on the Remote

The output goes to standard output. Its format depends on where it ends up:

| Where | A line has |
|---|---|
| a terminal | the time, the level in colour, the message |
| a file or a pipe | the time, the level, the message; no colour |
| the systemd journal (`JOURNAL_STREAM` is set) | the priority prefix and the message; no time, level or colour |

systemd sets `JOURNAL_STREAM` for a service whose output goes to the journal, as on the Remote. The journal records the
time and the priority itself, so the line starts with the priority of its level. The journal makes an entry of each
line, so a message with line breaks is written on one line, with spaces in place of the breaks:

| Level | Prefix | Priority |
|---|---|---|
| `error` | `<3>` | 3, error |
| `warn` | `<4>` | 4, warning |
| `info` | `<5>` | 5, notice |
| `debug`, `trace` | `<6>` | 6, informational |

Info and debug are one priority higher than syslog defines them: the journal of the Remote does not store priority 7,
so debug lines would be missing from the log export. A reader still tells info from debug by the priority. This is a
workaround until the Remote stores the debug level of drivers
([#160](https://github.com/unfoldedcircle/integration-rust-sdk/issues/160)).

**The feature `journald`.** With it, `logging::init` sends each record to the journal over its socket instead of
writing a line. It does so only when the standard output or the standard error of the process is the stream that
`JOURNAL_STREAM` names, and the journal answers. A record then keeps its fields, which `journalctl` can filter by with
the prefix `F_`, and a message of several lines stays one entry. The priorities are the same. In every other case the
lines are written as without the feature.

## Changing the level at runtime

A user can't set environment variables for a driver that runs on the Remote. The `LogHandle` that `logging::init`
returns changes the level while the driver runs:

| Method | What it does |
|---|---|
| `set_level(level)` | sets the level until the driver ends |
| `level()` | the current level |
| `default_level()` | the level without an override |
| `override_level(Some(level))` | sets the level and keeps it, also after a restart |
| `override_level(None)` | sets the default level again and forgets the override |
| `overridden_level()` | the override, if there is one |
| `level_field(id, label)` | a dropdown of the levels, with the current one selected |
| `override_field(id, label, default)` | a dropdown of `default` and the levels, with the override selected |

The levels per target of `RUST_LOG` stay with every change.

`override_level` is async. It keeps the override in the file `log_level.json` in the configuration directory
(`UC_CONFIG_HOME`, or else the current directory). `logging::init` starts with that level, whatever `UC_LOG_LEVEL`
says. A file that doesn't hold a level is ignored with a warning. If the file can't be written, `override_level`
returns a `ConfigError`, and the level is set all the same until the driver ends.

`logging::parse_override` turns the value of `override_field` into an override: `None` for `default`
(`logging::DEFAULT_LEVEL`), or else the level of that name.

**In the standard setup.** Hand the `LogHandle` to the [standard flow](setup/standard-flow.md):

```rust
let log = ucr_integration::logging::init();
let flow = DeviceSetupFlow::new(tv_setup, devices).with_log_level(log);
```

The menu of a later setup then has the action `log_level` ("Change the log level") as its last entry. Its page has a
note and a dropdown: "Default (info)", with the default level in brackets, and the five levels. The choice is an
override: it stays until the user sets it back to the default. The page needs no device. The examples
[`devices`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/devices.rs)
and [`setup_hub`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/setup_hub.rs)
use it.

**In a setup of your own.** Put one of the fields on a page and apply the answer:

```rust
let form = Form::new("Settings").field(log.level_field("log_level", "Log level"));
let input = ctx.ask(form).await?;
log.set_level(input.parse("log_level")?);
```

`level_field` changes the level of the running driver only. To keep it after a restart, use `override_field`,
`parse_override` and `override_level`.

## Tracing the messages

Message tracing logs the Integration API messages a driver exchanges with a Remote:

| `MessageTracing` | `UC_API_MSG_TRACING` | Logged |
|---|---|---|
| `Off` (default) | any other value | nothing |
| `Incoming` | `in` | the messages from a Remote |
| `Outgoing` | `out` | the messages to a Remote |
| `All` | `all` | both |

Set it in code with the builder, or with the environment variable. A value in code wins over the variable:

```rust
let integration = Integration::builder(metadata)
    .message_tracing(MessageTracing::All)
    .bind()
    .await?;
```

A traced message is logged at debug level on the target `ucr_integration::msg`, with its direction (`in` or `out`). So
tracing needs both: a mode other than `Off`, and debug for that target. `RUST_LOG` can turn on the messages without the
rest of debug:

```shell
UC_API_MSG_TRACING=all RUST_LOG=info,ucr_integration::msg=debug cargo run
```

With incoming tracing, the binary frames of a voice session are traced on the same target, by kind and size only,
never the audio: `voice_begin` and `voice_end` at debug, `voice_data` at trace.

**No secrets in the log.** Before a message is logged, the library replaces these values with `***`:

| What | Replaced |
|---|---|
| the keys `token`, `access_token`, `refresh_token`, `password`, `pin`, `client_secret`, `header_value` | their value |
| `setup_data` and `input_values` | every value: all the user entered during setup |
| a field `text`, `textarea` or `password` on a setup page | its value |
| `cookies` | the value of each cookie |

A string longer than 256 characters, such as an image, is replaced by its length: `<300 characters>`. A message that is
not JSON is logged as its size: `<12 bytes, not JSON>`.

Outside message tracing the library doesn't log the content of a message, only its name, kind, ids and size.

## What the library logs

The rustdoc documents only a few records by level:

| Level | What |
|---|---|
| `warn` | a `RUST_LOG` that can't be read; a kept override that isn't a level |
| `debug` | traced messages; each step of the [standard flow](setup/standard-flow.md) it enters or shows again, with its name and page id |
| `trace` | the `voice_data` frames of a voice session, with incoming tracing |
