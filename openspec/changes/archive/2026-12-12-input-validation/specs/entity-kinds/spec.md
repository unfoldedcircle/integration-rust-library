## ADDED Requirements

### Requirement: Definitions follow the documented option rules
Adding or redefining an entity SHALL fail with an error that names the option when an option
breaks a rule of the entity documentation: light colour temperature steps and media player
volume steps from 2 to 100, number and sensor decimals from 0 to 6, a number step of at least
0.000001, a climate target temperature step of at least 0.1, media player simple command names
of up to 20 uppercase letters, digits and `/_.:+#*°@%()?-`, and numbers that are not finite.

#### Scenario: Too few colour temperature steps
- **WHEN** the driver adds a light with one colour temperature step
- **THEN** adding fails with an error that names `color_temperature_steps`

#### Scenario: A limit that is not a number
- **WHEN** the driver adds a number entity whose minimum is NaN
- **THEN** adding fails with an error that names `min`

### Requirement: Attributes that are not finite numbers are left out
An update SHALL leave out a numeric attribute whose value is not a finite number, and log a
warning, instead of sending `null`, which means "no value".

#### Scenario: A value that is NaN
- **WHEN** the driver updates the value of a number entity with NaN
- **THEN** no `entity_change` with that value is sent and a warning is logged
