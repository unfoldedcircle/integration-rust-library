## MODIFIED Requirements

### Requirement: What the driver stores during a setup is kept
When the standard flow stores a device in place of a stored device with the same id, after the
settings pages, an own menu action or a pairing, it SHALL store the result of `DeviceSetup::merge`
of the device as it was when the setup took its copy, the device as it is stored at that moment,
and the device of the setup, in the same change of the store. The default of `merge` SHALL be
the device of the setup. A restored or new device SHALL be stored without `merge`.

#### Scenario: An address learned during the settings pages
- **WHEN** the driver stores a new address of a device while the user is on its settings page, and its `merge` keeps the stored address
- **THEN** the device is stored with the settings of the page and the new address

#### Scenario: A device paired again in a reset
- **WHEN** the driver stores a new address of a configured device while the user pairs it again in a reset, and its `merge` keeps the stored address
- **THEN** the device is stored with the settings of the setup and the new address

#### Scenario: The device before the setup
- **WHEN** the user configures a device whose address the driver changes meanwhile
- **THEN** `merge` gets the device with the address it had when the user chose it
