## ADDED Requirements

### Requirement: Metadata follows the lengths and formats of the API
Binding the driver SHALL fail with an error that names the field when the version or the
minimum Core API version is longer than 20 characters, the icon or the home page longer than
255, the developer name longer than 50, the developer URL longer than 255 or the developer
email longer than 100, or when the release date is not a date as `YYYY-MM-DD`.

#### Scenario: A release date in another format
- **WHEN** a driver with the release date `2026/12/11` binds
- **THEN** binding fails with an error that names `release_date`

#### Scenario: A long version
- **WHEN** a driver with a version of 21 characters binds
- **THEN** binding fails with an error that names `version`
