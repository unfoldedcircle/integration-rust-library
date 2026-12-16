# driver-template Specification

## Purpose

Gives a driver author a new driver that builds, runs and is packed into the archive the Remote
installs, generated from a template in this repository.

## Requirements

### Requirement: A new driver is generated from a template
The repository SHALL provide a cargo-generate template that asks for the project name, the
name of the driver and the developer, and generates a driver crate that builds, passes
clippy, runs, and reads its metadata from its `driver.json`.

#### Scenario: A generated driver runs
- **WHEN** a developer generates a driver and runs it
- **THEN** a Remote can connect to it and sees the name the developer entered

### Requirement: The generated driver packs its archive for the Remote
The generated driver SHALL have a script that builds a statically linked aarch64 binary and
packs a `.tar.gz` archive with `driver.json` in its root, carrying the version of the crate,
the binary as `bin/driver`, and the custom icon `driver.json` names, if any.

#### Scenario: The archive
- **WHEN** the developer runs the script
- **THEN** the archive has `driver.json` with the crate version and an aarch64 `bin/driver`

### Requirement: The template is checked on a schedule
A scheduled workflow, which can also be started by hand, SHALL generate a driver from the
template, build it against the library on the main branch, and pack its archive. Pull
requests SHALL NOT wait for it.

#### Scenario: A change breaks the template
- **WHEN** a merged change of the library makes the generated driver fail to build
- **THEN** the next run of the workflow fails

### Requirement: The archive is checked for an intro page
The packaging script of the template SHALL warn when `driver.json` has no `setup_data_schema`,
saying that the driver then has no setup, and SHALL still build the archive. The template's
`driver.json` SHALL have an intro page with the checkbox `uc.expert`.

#### Scenario: A driver without setup
- **WHEN** `package.sh` runs with a `driver.json` without `setup_data_schema`
- **THEN** it prints a warning and builds the archive
