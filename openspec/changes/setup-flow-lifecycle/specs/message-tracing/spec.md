# Spec Delta

## ADDED Requirements

### Requirement: Values of a setup page are not traced
In a traced setup page the driver SHALL replace the value of each text, text area and password
field with `***`. The labels, ids and the other fields SHALL be traced as they are.

#### Scenario: A backup in a text area
- **WHEN** the setup flow shows a page with a text area that holds the configuration, while outgoing tracing is on
- **THEN** the logged value of the text area is `***`
