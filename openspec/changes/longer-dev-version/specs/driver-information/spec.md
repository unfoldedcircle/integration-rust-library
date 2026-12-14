## MODIFIED Requirements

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
