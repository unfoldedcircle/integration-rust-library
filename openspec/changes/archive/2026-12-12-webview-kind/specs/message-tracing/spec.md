# Spec Delta

## ADDED Requirements

### Requirement: The secrets of a web view are not traced
In a traced message, the driver SHALL replace the password, the token and the header value
of the credentials of a web view, and the value of each of its cookies.

#### Scenario: Available entities with a web view
- **WHEN** the available entities with a web view that has a bearer token and a cookie are sent with message tracing on
- **THEN** the traced message has neither the token nor the value of the cookie
