# Spec Delta

## ADDED Requirements

### Requirement: A web view is defined in typed form
A driver SHALL be able to define a web view entity with its page and, optionally, its
credentials, certificate exception, cookies, zoom, background colour, user agent, navigation
controls, reload interval, device state API and button actions, without writing JSON. The
definition SHALL have the form the Integration API documents. A web view SHALL need no
handler code, and its state SHALL be reportable.

#### Scenario: A dashboard with a token
- **WHEN** a driver defines a web view for `https://dashboard.example.com/energy` with a bearer token, the desktop user agent and a zoom of 70
- **THEN** the options are `url`, `auth` with `type` `bearer` and the `token`, `user_agent` `desktop` and `zoom` 70

#### Scenario: The web server is down
- **WHEN** the driver reports the state unavailable for the web view
- **THEN** subscribed Remotes receive `entity_change` with state `UNAVAILABLE`

### Requirement: The page and the credentials of a web view are checked
When a web view is added or redefined, the driver SHALL be told of a page or of credentials
a Remote would refuse, with the option named: a page that is not an absolute `http` or
`https` URL, is longer than 2048 characters or contains a user name; credentials without
their required part, with a header that cannot be set, or with a value that is too long or
has characters that are not allowed.

#### Scenario: A password in the URL
- **WHEN** a driver adds a web view for `https://user:secret@host/`
- **THEN** adding fails with an error that names the option `url`, and the entity is not added

#### Scenario: A header that cannot be set
- **WHEN** a driver sets credentials with the header `Cookie`
- **THEN** adding fails with an error that names the option `auth.header_name`

### Requirement: The other options of a web view are checked
When a web view is added or redefined, the driver SHALL be told of these options a Remote
would refuse, with the option named: a certificate fingerprint that is not 64 hexadecimal
digits; more than 20 cookies or a cookie with an invalid name, value or path; a zoom outside
25 to 400; a background colour that is not `#RRGGBB`; a reload interval that is neither 0 nor
10 to 86400; a custom user agent that is empty, too long or not visible ASCII; an action
for a button with a fixed function.

#### Scenario: A zoom that is too small
- **WHEN** a driver sets a zoom of 10
- **THEN** adding fails with an error that names the option `zoom`

#### Scenario: A button with a fixed function
- **WHEN** a driver sets an action for the HOME button
- **THEN** adding fails with an error that names the button
