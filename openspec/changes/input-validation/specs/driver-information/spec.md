## MODIFIED Requirements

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

## ADDED Requirements

### Requirement: Incomplete metadata is rejected before the driver listens
Binding the driver SHALL fail with an error that names the field when the version of the
metadata is empty, or when the name or the description has a language key that is not a valid
language code. A valid language code is two lowercase letters with an optional region, such as
`en` or `de_CH`.

#### Scenario: No version
- **WHEN** a driver whose metadata has an empty version binds
- **THEN** binding fails with an error that names `version`
