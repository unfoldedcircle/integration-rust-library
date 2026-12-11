# Spec Delta

## ADDED Requirements

### Requirement: A driver can serve secure WebSocket
When the library is built with the `tls` feature and the driver configures a secure listener
with a certificate and its private key, the driver SHALL accept secure WebSocket connections
on that listener and serve them exactly as plain connections. The plain listener SHALL keep
serving next to it, unless the driver chose to serve secure WebSocket only; then the driver
SHALL NOT listen for plain connections.

#### Scenario: Both listeners
- **WHEN** a driver listens for plain WebSocket on one port and for secure WebSocket on another
- **THEN** a Remote that connects to either port is authenticated and gets its requests answered

#### Scenario: Secure only
- **WHEN** a driver is configured to serve secure WebSocket only
- **THEN** it listens on the secure port alone

### Requirement: A failed TLS handshake affects only its connection
A connection to the secure listener that does not complete the TLS handshake within 10 seconds,
or fails it, SHALL be dropped. The driver SHALL keep serving the other connections and accept
new ones.

#### Scenario: A plain connection to the secure port
- **WHEN** a client sends a plain WebSocket request to the secure listener
- **THEN** the connection is dropped and a Remote that connects with TLS afterwards is served

### Requirement: An unusable TLS configuration is reported before the driver listens
A certificate or key that cannot be read or does not fit together, and the absence of a
cryptography provider, SHALL be reported as an error when the TLS configuration is created,
and SHALL NOT panic.

#### Scenario: Not a certificate
- **WHEN** a driver creates a TLS configuration from a file that holds no certificate
- **THEN** it gets an error that names the problem
