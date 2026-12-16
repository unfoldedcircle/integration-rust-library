## ADDED Requirements

### Requirement: The archive is checked for an intro page
The packaging script of the template SHALL warn when `driver.json` has no `setup_data_schema`,
saying that the driver then has no setup, and SHALL still build the archive. The template's
`driver.json` SHALL have an intro page with the checkbox `uc.expert`.

#### Scenario: A driver without setup
- **WHEN** `package.sh` runs with a `driver.json` without `setup_data_schema`
- **THEN** it prints a warning and builds the archive
