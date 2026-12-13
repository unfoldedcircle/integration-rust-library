## MODIFIED Requirements

### Requirement: The setup timeout follows the environment
The driver SHALL take the setup timeout from `UC_SETUP_TIMEOUT`, in seconds, `0` for none. If
the variable is not set, it SHALL take the timeout the driver sets in code, or else the default.
A value that is not a whole number SHALL fail the start of the driver.

#### Scenario: A longer setup on the Remote
- **WHEN** a driver is started with `UC_SETUP_TIMEOUT=600` and sets no setup timeout in code
- **THEN** a setup ends after 600 seconds

#### Scenario: Set in code
- **WHEN** a driver sets a setup timeout of 3600 seconds and is started without `UC_SETUP_TIMEOUT`
- **THEN** a setup ends after 3600 seconds

#### Scenario: Set in code and in the environment
- **WHEN** a driver sets a setup timeout of 3600 seconds and is started with `UC_SETUP_TIMEOUT=600`
- **THEN** a setup ends after 600 seconds
