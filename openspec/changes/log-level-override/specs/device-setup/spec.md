## ADDED Requirements

### Requirement: The menu can offer expert settings
A driver SHALL be able to have the menu of a reconfiguration offer expert settings with a
checkbox `expert`, unticked. When the user ticks it, the standard flow SHALL show the expert
settings instead of doing the chosen action: a field `log_level` to override the default log
level or set it back. The choice SHALL be applied and the setup SHALL complete.

#### Scenario: Debug for a while
- **WHEN** the user ticks `expert`, chooses any action and then the level debug
- **THEN** the driver logs at debug, the action was not done, and the setup is complete

#### Scenario: A driver without expert settings
- **WHEN** the driver does not offer them
- **THEN** the menu has no checkbox `expert`
