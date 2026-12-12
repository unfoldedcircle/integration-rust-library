# Spec Delta

## ADDED Requirements

### Requirement: The setup timeout follows the environment
Unless the driver sets the setup timeout in code, the driver SHALL take it from
`UC_SETUP_TIMEOUT`, in seconds, `0` for none. A value that is not a whole number SHALL fail the
start of the driver.

#### Scenario: A longer setup on the Remote
- **WHEN** a driver is started with `UC_SETUP_TIMEOUT=600` and sets no setup timeout in code
- **THEN** a setup ends after 600 seconds

#### Scenario: Set in code
- **WHEN** a driver sets a setup timeout of 60 seconds and is started with `UC_SETUP_TIMEOUT=600`
- **THEN** a setup ends after 60 seconds
