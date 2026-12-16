# {{driver_name}}

An integration driver for the Unfolded Circle Remote, built with
[ucr-integration](https://github.com/unfoldedcircle/integration-rust-sdk).

## Run it on your computer

```shell
cargo run
```

Then register it in the Remote as an external integration with the URL `ws://<address of this computer>:9090`.

## Install it on the Remote

The Remote runs a statically linked aarch64 binary. [cross](https://github.com/cross-rs/cross) builds it in Docker:

```shell
cargo install cross --version 0.2.5 --locked
./package.sh
```

On a Mac with Apple silicon, cross 0.2.5 runs its amd64 images under emulation, and needs a toolchain it cannot use
directly. Once:

```shell
rustup toolchain add stable-x86_64-unknown-linux-gnu --profile minimal --force-non-host
```

and for each build:

```shell
CROSS_CONTAINER_OPTS="--platform linux/amd64" ./package.sh
```

The script writes `target/dist/<driver_id>-<version>-aarch64.tar.gz`. Install it in the web configurator of the Remote:
in the integrations, choose _Add new_, then _Install custom_. See
[Custom driver installation on the Remote](https://github.com/unfoldedcircle/core-api/blob/main/doc/integration-driver/driver-installation.md).

The workflow in `.github/workflows/build.yml` builds the archive for every push, and attaches it to a release for a tag
`v*`.

## The metadata

`driver.json` is what the Remote shows of the driver: its id, name, icon and description. The binary reads it too. Its
`version` stays empty; the version comes from `Cargo.toml`, with at most 20 characters, which the Remote allows in an
archive. For an icon of your own, put the file next to
`driver.json` and set `"icon": "custom:<file>"`. `package.sh` reads `driver_id`, `version` and `icon` line by line: keep each on a line of its
own.

`setup_data_schema` is the intro page of the setup. The Remote reads it from `driver.json` when it installs the driver,
shows it at every setup and keeps it until the version changes: keep it to information, and the checkbox `uc.expert` of
the advanced setup of the standard setup flow. Without it the driver has no setup, and `package.sh` warns.
