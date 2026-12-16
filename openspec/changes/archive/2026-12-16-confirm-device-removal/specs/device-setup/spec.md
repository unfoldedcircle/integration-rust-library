## MODIFIED Requirements

### Requirement: An action for a device asks for the device on its own page
After the user chose an action for a device in the menu, `configure`, `remove` or an own action
for a device, the standard flow SHALL show a page with the configured devices in a field
`device`, for `configure` only those with settings pages, and apply the action to the chosen
one. With one device to choose from, the page SHALL be skipped, except for `remove`. Other
actions SHALL show no device page.

#### Scenario: Two devices to configure
- **WHEN** two configured devices have settings pages and the user chooses `configure`
- **THEN** a page asks for one of the two, and the settings pages of the chosen one follow

#### Scenario: One device
- **WHEN** one device is configured and the user chooses `remove`
- **THEN** the device page lists that device, and it is removed only after the user confirms the page

#### Scenario: An action for all devices
- **WHEN** the user chooses `backup_restore`, `add`, `reset` or an own action without a device
- **THEN** no device page is shown
