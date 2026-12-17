# Packaging and running a driver

A driver runs in one of two places: installed on the Remote, or on another host in the local network, where the Remote
connects to it as an external integration. The code is the same. What changes is how it is built and what the
environment tells it.

This chapter starts from a driver generated from the
[template](https://github.com/unfoldedcircle/integration-rust-sdk/tree/main/template), see the
[quick start](quick-start.md#a-driver-of-your-own).

## `driver.json` and `DriverMetadata`

The metadata is what the Remote shows of the driver. Most drivers keep it in `driver.json` and compile the file in. The
template does this in `main.rs`:

```rust
let metadata = DriverMetadata::from_json(include_str!("../driver.json"))?
    .with_version(env!("CARGO_PKG_VERSION"));
```

The same file goes into the install archive, so the binary and the Remote read the same metadata.

| Field | Required | In code | Limit |
|---|---|---|---|
| `driver_id` | yes | `DriverMetadata::new` | not empty; unique among the drivers of a Remote |
| `name` | yes | `DriverMetadata::new` | not empty; language keys such as `en` or `de_CH` |
| `version` | yes, may be `""` | `with_version` | 40 characters, see below |
| `min_core_api` | no | `with_min_core_api` | 20 characters |
| `icon` | no | `with_icon` | 255 characters |
| `description` | no | `with_description` | language keys such as `en` or `de_CH` |
| `developer` | no | `with_developer` | `name` 50, `url` 255, `email` 100 characters |
| `home_page` | no | `with_home_page` | 255 characters |
| `release_date` | no | `with_release_date` | `YYYY-MM-DD` |
| `port` | no | `with_port` | the port to listen on; not sent to the Remote |

Fields that `DriverMetadata` has no method for, such as `setup_data_schema`, are kept and sent to the Remote unchanged.
`from_json` fails if the text is not JSON, if `driver_id`, `name` or `version` is missing, or if `driver_id` or `name`
is empty. The error names the field. The other limits are checked at `bind`, which fails with
`Error::InvalidMetadata`.

### The version

In the template, `version` in `driver.json` stays empty. The version comes from `Cargo.toml`, through
`CARGO_PKG_VERSION`. `package.sh` writes it into the `driver.json` of the archive.

| Length of the version | At `bind` | `package.sh` |
|---|---|---|
| empty | fails: `` `version` is empty `` | — |
| 1 to 20 characters | fine | packs the archive |
| 21 to 40 characters | a warning in the log; the driver runs | refuses: the Remote refuses the archive |
| more than 40 characters | fails | refuses |

The 40 characters leave room for a local build with a version from `git describe`, such as
`0.0.4-pre04-31-g7e804a1-dirty`. Such a driver runs on another host. An install archive allows only 20 characters.
SemVer is preferred.

### The icon

`"icon": "uc:integration"` names an icon of the Remote. For an icon of your own, put the file next to `driver.json` and
set `"icon": "custom:<file>"`. `package.sh` copies the file into the archive.

`package.sh` reads `driver_id`, `version` and `icon` line by line, with `sed`. Keep each of them on a line of its own.

## Building for the Remote

The Remote runs a statically linked aarch64 binary. `package.sh` builds it with
[cross](https://github.com/cross-rs/cross), which needs Docker, for the target `aarch64-unknown-linux-musl`:

```shell
cargo install cross --version 0.2.5 --locked
./package.sh
```

On a Mac with Apple silicon, cross 0.2.5 runs its amd64 images under emulation. Add the toolchain once, and pass the
platform on each build:

```shell
rustup toolchain add stable-x86_64-unknown-linux-gnu --profile minimal --force-non-host
CROSS_CONTAINER_OPTS="--platform linux/amd64" ./package.sh
```

The script:

1. reads the version from `Cargo.toml` and `driver_id` from `driver.json`;
2. stops if the version has more than 20 characters;
3. builds the release binary with `cross`;
4. packs the archive and prints its path.

The release profile of the template has `lto = true`, `codegen-units = 1` and `strip = true`, to keep the binary small.

The archive is `target/dist/<driver_id>-<version>-aarch64.tar.gz`:

| Path in the archive | What |
|---|---|
| `driver.json` | the `driver.json` of the project, with the version of `Cargo.toml` |
| `bin/driver` | the binary |
| `<file>` | the custom icon, if `icon` is `custom:<file>` |

Install the archive in the web configurator of the Remote: in the integrations, choose _Add new_, then
_Install custom_. See
[Custom driver installation on the Remote](https://github.com/unfoldedcircle/core-api/blob/main/doc/integration-driver/driver-installation.md).

### The CI workflow

The template has `.github/workflows/build.yml`. `cargo generate` copies it as it is, since its GitHub expressions look
like the placeholders of the template.

| Trigger | What runs |
|---|---|
| a push to `main`, a pull request | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, then `package.sh`; the archive is uploaded as the workflow artifact `driver` |
| a tag `v*` | the same, then a GitHub release for the tag, with the archive attached |

## On the Remote and on another host

`bind` reads the environment of the process. The Remote configures a driver it runs with environment variables. On
another host, nothing needs to be set: the defaults work.

| | On the Remote | On another host |
|---|---|---|
| Binary | aarch64, statically linked, from `package.sh` | `cargo run`, any target |
| Address and port | set by the Remote | all IPv4 interfaces, port 9090 by default |
| Registered as | an installed custom driver | an external integration, `ws://<address of the host>:<port>` |
| mDNS advertisement | off: the Remote sets `UC_DISABLE_MDNS_PUBLISH` to `true` | on |
| Configuration directory | `UC_CONFIG_HOME`, set by the Remote | the current directory |
| Writable directories | only `config_dir()` and `data_dir()`; kept on an update of the driver | wherever the process may write |
| Log output | to the systemd journal, with priorities | to standard output, with time and level, unless systemd sends it to the journal |
| Authentication token | none: every Remote that can reach the driver may use it | optional, `auth_token` |
| Stopped by | SIGTERM | Ctrl-C or SIGTERM, with `run_until_shutdown` |

### The environment variables

An empty variable counts as not set. A value that cannot be used for the address, the port or the setup timeout makes
`bind` fail with `Error::InvalidEnvironment`, which names the variable.

| Variable | Setting | Default | Code or environment |
|---|---|---|---|
| `UC_INTEGRATION_INTERFACE` | the IP address to listen on | all IPv4 interfaces (`0.0.0.0`) | code: `listen` wins |
| `UC_INTEGRATION_HTTP_PORT` | the port to listen on | the `port` of the metadata, or else 9090 | code: `listen` wins; the variable wins over the `port` of the metadata |
| `UC_API_MSG_TRACING` | message tracing: `in`, `out` or `all`; any other value: none | none | code: `message_tracing` wins |
| `UC_DISABLE_MDNS_PUBLISH` | `true` or `1`: no mDNS advertisement; any other value: advertise | advertise | code: `mdns` wins |
| `UC_MDNS_LOCAL_HOSTNAME` | the host name of the mDNS advertisement | made from the driver id | environment only |
| `UC_SETUP_TIMEOUT` | how long a setup may take, in whole seconds; `0` for no limit | no limit | **environment**: it wins over `setup_timeout` |
| `UC_CONFIG_HOME` | `config::config_dir()` | the current directory | environment only |
| `UC_DATA_HOME` | `config::data_dir()` | `config_dir()` | environment only |
| `UC_LOG_LEVEL` | the log level of `logging::init`: `trace`, `debug`, `info`, `warn` or `error` | `info` | code: `logging::init_with_level` wins |
| `RUST_LOG` | the log level and levels per target | — | environment: it wins over the code and `UC_LOG_LEVEL` |
| `UC_ARTWORK_CACHE_SIZE_MB` | feature `artwork`: the most the cached images may take, in MB; `0` keeps them in memory | 100 | **environment**: it wins over `ArtworkConfig::cache_size_mb` |
| `UC_ARTWORK_BASE_URL` | feature `artwork`: the start of all artwork URLs, see [Artwork](artwork.md#the-address-in-the-url) | the address each Remote connected to | **environment**: it wins over `ArtworkConfig::base_url` |

[Logging and debugging](logging.md) explains the log levels. `UC_SETUP_TIMEOUT`, `RUST_LOG` and the two artwork
variables are the settings where the environment wins over the code. Set a longer limit for a setup in code
with `setup_timeout`; whoever runs the driver can still change it. Without either, a setup has no limit of its own: the
UI of the Remote has its own and aborts the setup.

`listen_tls_only` (feature `tls`) does not use `UC_INTEGRATION_INTERFACE` and `UC_INTEGRATION_HTTP_PORT`, see
[TLS](#tls).

### Other settings of the builder

These are set in code only:

| Method | Default | What |
|---|---|---|
| `command_timeout` | 10 seconds | how long a command may take, the wait behind other commands of its device included |
| `heartbeat` | 20 s interval, 40 s timeout | the ping to a Remote, and when a silent connection is closed |
| `max_message_size` | 256 KiB | the largest message a Remote may send |
| `max_connections` | 10 | how many connections may be open at once |
| `auth_token` | none | a token Remotes must authenticate with |

`bind` fails with `Error::InvalidSetting` for a zero command timeout, a zero heartbeat interval, a heartbeat timeout
shorter than the interval, or zero for the message size or the connections.

Port 0 in `listen` lets the operating system choose a free port. `Integration::local_addr` returns the port it chose:

```rust
let integration = Integration::builder(metadata)
    .listen(([127, 0, 0, 1], 0))
    .bind()
    .await?;
info!("listening on {}", integration.local_addr());
```

## mDNS

### The advertisement

With the feature `mdns`, which is a default feature, a running driver advertises itself so that Remotes in the local
network find it:

| | Value |
|---|---|
| Service type | `_uc-integration._tcp` |
| Instance name | the driver id |
| Host name | `UC_MDNS_LOCAL_HOSTNAME`, or else the driver id with every character other than a letter or digit replaced by `-`, with `.local.` |
| Port | the port the driver listens on |
| TXT record | `name`, `developer`, `ver` (the driver version), `ver_api`, `pwd` (`true` if a token is set) |
| TXT record with TLS | `wss_port=<port>` next to plain WebSocket; `wss=true` for secure WebSocket only |

A TXT entry `key=value` longer than 255 bytes is cut to fit, with a warning. If the advertisement cannot be published,
the driver logs a warning and serves Remotes all the same: a Remote can still connect by address. At shutdown the
driver withdraws the advertisement.

The driver does not advertise itself when:

- `UC_DISABLE_MDNS_PUBLISH` is `true` or `1`, as it is on the Remote;
- the code calls `mdns(false)` on the builder; `mdns(true)` advertises whatever the environment says;
- the library is built without the feature `mdns`.

### Discovering devices

Discovery is how a driver finds its own devices in the network, see `IntegrationHandle::discovery` and the module
`discovery`. The library does not tie it to one mDNS implementation. An `MdnsProvider` does the work, and the driver
uses the same interface whichever provider it is:

| Provider | What | When |
|---|---|---|
| `AvahiBrowse` | asks the avahi daemon of the machine with the `avahi-browse` tool | tried first: where avahi runs, as on the Remote and on most Linux systems, it already listens to the network |
| `InProcessMdns` (feature `mdns`) | speaks mDNS in the process, with the `mdns-sd` crate | where `avahi-browse` is not installed, or ends before it reports anything |
| your own | a type that implements `MdnsProvider` | set with `IntegrationBuilder::mdns_discovery`; it replaces the two above |

A provider that cannot work on the machine returns `DiscoveryError::Unavailable` from `browse`, and the library tries
the next one.

## TLS

With the feature `tls`, a driver can serve secure WebSocket (`wss`). The library uses `rustls` and brings no
cryptography of its own: the driver installs a rustls `CryptoProvider` once, before it creates the `TlsConfig`.

```toml
[dependencies]
ucr-integration = { git = "https://github.com/unfoldedcircle/integration-rust-sdk", features = ["tls"] }
```

```rust
rustls::crypto::aws_lc_rs::default_provider().install_default().ok();

let tls = TlsConfig::from_pem_files("certificate.pem", "key.pem")?;
let integration = Integration::builder(metadata)
    .listen_tls(([0, 0, 0, 0], 9443), tls)
    .bind()
    .await?;
```

| Method | Plain WebSocket | Secure WebSocket | mDNS advertises |
|---|---|---|---|
| `listen_tls` | on the address of `listen` or of the environment | on its own address | the plain port, with `wss_port` |
| `listen_tls_only` | none; `listen` and the environment variables for it are not used | on its own address | the secure port, with `wss=true` |

`TlsConfig::from_pem` takes the PEM text, and `from_pem_files` reads two files once. A `TlsConfig` can also be made from
a `rustls::ServerConfig` with `into()`, for example to replace the certificate while the driver runs.
`Integration::tls_local_addr` returns the address of the secure listener. The Remote has to trust the certificate.

## Shutdown

A driver serves Remotes with one of three methods of `Integration`:

| Method | Serves until |
|---|---|
| `run_until_shutdown` | Ctrl-C, or on Unix the signal SIGTERM, which is how the Remote stops a driver |
| `run_until(future)` | the future completes, such as a `ShutdownSignal` |
| `run` | the task is cancelled |

`run_until_shutdown` catches the signals from its call on. A signal that comes before, while the driver loads its
configuration or connects its devices, ends the process without a clean stop. The Remote can send SIGTERM then too.
A `ShutdownSignal` catches them from its creation on: create it first in `main`, and run with `run_until(signal)`. A
signal during the start then ends the driver as one after it does:

```rust
let signal = ShutdownSignal::new();
let integration = Integration::builder(metadata).bind().await?;
// Load the configuration, start the devices.
integration.run_until(signal).await
```

The template does so. When the driver stops, it:

- accepts no new connection;
- closes the open connections with WebSocket close code 1001, and drops those not closed after 5 seconds;
- withdraws the mDNS advertisement.

With `run_until_shutdown` or a `ShutdownSignal`, a second Ctrl-C or SIGTERM while the driver shuts down ends the
process at once, also in the driver's own code after the call: for a shutdown that hangs, such as one that waits for a device that doesn't answer.

Each method returns `Error::Stopped` if the driver stopped by itself because of an internal failure. Return the result
from `main`, so that the process ends with an error then.

An `Integration` that is dropped without having run stops its engine as well.
