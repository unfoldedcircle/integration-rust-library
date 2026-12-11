# remote-authentication Specification

## Purpose

Decides whether a Remote may use the driver: with a token in the connection request, with a token
in a message, or without a token when the driver has none.

## Requirements

### Requirement: A driver without a token accepts every Remote
A driver that has no token configured SHALL send the `authentication` response with code 200
and request id 0 as the first message of every connection, with its name and versions as data.

#### Scenario: Connecting without a token
- **WHEN** a Remote connects to a driver that has no token
- **THEN** the first message it receives is `authentication` with code 200 and `req_id` 0

### Requirement: A token in the connection request is checked before the upgrade
When a token is configured and the connection request carries an `auth-token` header, the driver
SHALL upgrade the connection only if the header equals the token, and then send
`authentication` with code 200. Otherwise it SHALL answer the request with HTTP status 401.

#### Scenario: The header token matches
- **WHEN** a Remote connects with the configured token in the `auth-token` header
- **THEN** the connection is established and the Remote receives `authentication` with code 200

#### Scenario: The header token is wrong
- **WHEN** a Remote connects with another value in the `auth-token` header
- **THEN** the request is answered with HTTP status 401 and no WebSocket connection is established

### Requirement: A Remote without a header token authenticates by message
When a token is configured and the connection request has no `auth-token` header, the driver
SHALL send the `auth_required` event first. It SHALL answer the `auth` request with
`authentication` and code 200 if the token matches, and with code 401 followed by closing the
connection if it does not.

#### Scenario: The message token matches
- **WHEN** a Remote answers `auth_required` with an `auth` request that carries the configured token
- **THEN** it receives `authentication` with code 200 and the request id of its `auth` request

#### Scenario: The message token is wrong
- **WHEN** a Remote sends an `auth` request with another token
- **THEN** it receives `authentication` with code 401 and the connection is closed

### Requirement: An unauthenticated Remote is not served
Until a Remote has authenticated, the driver SHALL answer every request other than `auth` with
a `result` response with code 401, SHALL ignore its events and SHALL send it no events. It SHALL
close a connection that has not authenticated within 10 seconds.

#### Scenario: A request before authenticating
- **WHEN** a Remote that has not authenticated sends `get_driver_metadata`
- **THEN** it receives a `result` response with code 401

#### Scenario: A Remote never authenticates
- **WHEN** a Remote does not send a valid `auth` request within 10 seconds after `auth_required`
- **THEN** the driver closes the connection
