## ADDED Requirements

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

## REMOVED Requirements

### Requirement: A driver with a setup flow has a first setup page
**Reason**: The Integration API defines a driver without `setup_data_schema` as one without setup; the library must not make up the page.
**Migration**: Give the intro page in `setup_data_schema` of `driver.json`, which the Remote reads at installation.
