# driver-information Specification

## Purpose

Tells a Remote what the driver is (its metadata and versions) and whether it can currently reach
its devices (the device state), and learns from each Remote what it supports.

## Requirements

### Requirement: Driver metadata comes from driver.json or from code
A driver developer SHALL be able to provide the driver metadata as the JSON text of a
`driver.json` file or by building it in code. Metadata without a driver id, an English or other
name, or a version SHALL be rejected with an error that names the missing field. Fields of the
JSON text the library does not know SHALL be kept.

#### Scenario: A complete driver.json
- **WHEN** the metadata is created from a `driver.json` with `driver_id`, `name` and `version`
- **THEN** it is accepted and its fields can be read back

#### Scenario: A driver.json without a version
- **WHEN** the metadata is created from JSON that has no `version`
- **THEN** creating it fails with an error that names `version`

### Requirement: The driver reports its metadata
The driver SHALL answer `get_driver_metadata` with a `driver_metadata` response that contains
the metadata, including the fields it does not know, and without the listening port.

#### Scenario: Requesting the metadata
- **WHEN** a Remote sends `get_driver_metadata`
- **THEN** it receives `driver_metadata` with the driver id, name and version of the metadata

### Requirement: The driver reports its versions
The driver SHALL answer `get_driver_version` with a `driver_version` response that contains
the name of the driver, the driver version of the metadata and the Integration API version the
library implements. The name SHALL be the English name, or else the name in another language.
The same data SHALL be sent with `auth_required` and with a successful `authentication`.

#### Scenario: Requesting the version
- **WHEN** a Remote sends `get_driver_version` to a driver with version `1.2.3`
- **THEN** it receives `driver_version` whose `version.driver` is `1.2.3` and whose `version.api` is set

#### Scenario: The name of the driver
- **WHEN** a Remote sends `get_driver_version` to a driver named `Hue` in English and `Hue DE` in German
- **THEN** the `name` of the response is `Hue`

### Requirement: The driver reports its device state
The driver SHALL answer `get_device_state` and the `connect` event with a `device_state` event
that carries the state the driver set last. Before the driver sets a state, it is `CONNECTED`:
a driver that runs can be talked to.

#### Scenario: Requesting the state
- **WHEN** a Remote sends `get_device_state` after the driver set the state to error
- **THEN** it receives a `device_state` event with state `ERROR`

#### Scenario: A driver that set no state
- **WHEN** a Remote sends `get_device_state` to a driver that never set its device state
- **THEN** it receives a `device_state` event with state `CONNECTED`

### Requirement: Device state changes are broadcast
When the driver sets a device state that differs from the current one, the driver SHALL send a
`device_state` event to every authenticated Remote that is not in standby. Setting the same state
again SHALL send nothing.

#### Scenario: The state changes
- **WHEN** the driver sets the state to error while two Remotes are connected
- **THEN** both receive a `device_state` event with state `ERROR`

#### Scenario: The state is set again
- **WHEN** the driver sets the state it already has
- **THEN** no event is sent

### Requirement: A Remote in standby receives no events
After a Remote has sent `enter_standby`, the driver SHALL send it no events until it sends
`exit_standby`. On `exit_standby` the driver SHALL send it the current `device_state`.

#### Scenario: A change during standby
- **WHEN** the device state changes while a Remote is in standby and the Remote then sends `exit_standby`
- **THEN** it receives no event during standby and one `device_state` event with the current state afterwards

### Requirement: The driver asks each Remote what it supports
After a Remote has authenticated, the driver SHALL send it the requests `get_version`,
`get_supported_entity_types` and `get_localization_cfg`. A Remote that does not answer SHALL be
served all the same.

#### Scenario: A Remote that does not answer
- **WHEN** a Remote never answers `get_version`
- **THEN** its other requests are answered as usual

### Requirement: Incomplete metadata is rejected before the driver listens
Binding the driver SHALL fail with an error that names the field when the version of the
metadata is empty, or when the name or the description has a language key that is not a valid
language code. A valid language code is two lowercase letters with an optional region, such as
`en` or `de_CH`.

#### Scenario: No version
- **WHEN** a driver whose metadata has an empty version binds
- **THEN** binding fails with an error that names `version`

### Requirement: Metadata follows the lengths and formats of the API
Binding the driver SHALL fail with an error that names the field when the version is longer than
40 characters, the minimum Core API version longer than 20, the icon or the home page longer
than 255, the developer name longer than 50, the developer URL longer than 255 or the developer
email longer than 100, or when the release date is not a date as `YYYY-MM-DD`. A version of 21
to 40 characters SHALL be accepted with a warning, since an install archive allows only 20.

#### Scenario: A release date in another format
- **WHEN** a driver with the release date `2026/12/11` binds
- **THEN** binding fails with an error that names `release_date`

#### Scenario: A long version
- **WHEN** a driver with a version of 41 characters binds
- **THEN** binding fails with an error that names `version`

#### Scenario: A version of a local build
- **WHEN** a driver with the version `0.0.4-pre04-31-g7e804a1-dirty` binds
- **THEN** it binds, and logs a warning that the version is too long for an install archive

### Requirement: A setup flow needs an intro page
A driver whose metadata has no intro page (`setup_data_schema`) SHALL report none and SHALL NOT
use a setup flow it registered: the Remote sets it up without a setup, and `bind` SHALL log a
warning that names the missing page. A driver whose standard flow has an intro page without the
field `uc.expert` SHALL log a warning that names the missing field.

#### Scenario: A flow without an intro page
- **WHEN** a driver registers a setup flow, has no intro page and binds
- **THEN** its metadata has no setup page, and the log has a warning that the setup flow is not used

#### Scenario: A standard flow without the checkbox
- **WHEN** a driver with the standard flow binds with an intro page without the field `uc.expert`
- **THEN** the log has a warning that names the field `uc.expert`
