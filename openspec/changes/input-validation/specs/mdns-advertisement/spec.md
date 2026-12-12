## ADDED Requirements

### Requirement: Long TXT values are cut
A value of the TXT record whose entry `key=value` would have more than 255 bytes SHALL be cut,
at a character boundary, to fit, and the driver SHALL log a warning.

#### Scenario: A long driver name
- **WHEN** a driver whose name has 300 characters is advertised
- **THEN** the advertisement is published with the name cut to fit
