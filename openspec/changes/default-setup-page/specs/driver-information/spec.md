## ADDED Requirements

### Requirement: A driver with a setup flow has a first setup page
When a driver has a setup flow and its metadata has no first setup page, the metadata the
driver reports SHALL have a first setup page of the library: a title and a note that says how to
start the setup, in every language of the library's catalog. A first page the driver gives SHALL
be reported as it is, and a driver without a setup flow SHALL report none.

#### Scenario: A flow without a first page
- **WHEN** a driver with a setup flow and without a first setup page is asked for its metadata
- **THEN** the metadata has a setup page with the title "Setup" and one note field

#### Scenario: A driver without a setup flow
- **WHEN** a driver without a setup flow and without a first setup page is asked for its metadata
- **THEN** the metadata has no setup page
