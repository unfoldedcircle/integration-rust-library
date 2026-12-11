# environment-settings Specification

## Purpose

Lets the Remote, or whoever starts a driver, configure it through environment variables, as the
drivers built with the Node.js and Python libraries are configured.

## Requirements

### Requirement: The listening address follows the environment
Unless the driver sets an address in code, it SHALL listen on the address in
`UC_INTEGRATION_INTERFACE` (default: all IPv4 interfaces) and on the port in
`UC_INTEGRATION_HTTP_PORT` (default: the port of the driver metadata, or else 9090). A value
that is not an IP address or a port number SHALL make starting fail with an error that names the
variable.

#### Scenario: The Remote assigns a port
- **WHEN** a driver is started with `UC_INTEGRATION_HTTP_PORT=9321` and sets no address in code
- **THEN** it listens on port 9321

#### Scenario: An address set in code
- **WHEN** a driver sets its address in code and `UC_INTEGRATION_HTTP_PORT` is set
- **THEN** it listens on the address set in code

#### Scenario: An invalid port
- **WHEN** a driver is started with `UC_INTEGRATION_HTTP_PORT=abc`
- **THEN** starting fails with an error that names `UC_INTEGRATION_HTTP_PORT`

### Requirement: Message tracing follows the environment
Unless the driver sets message tracing in code, the driver SHALL trace messages according to
`UC_API_MSG_TRACING`: `in` for incoming, `out` for outgoing, `all` for both, anything else or
unset for none.

#### Scenario: Tracing switched on from outside
- **WHEN** a driver is started with `UC_API_MSG_TRACING=all` and sets no tracing in code
- **THEN** incoming and outgoing messages are traced

### Requirement: Directories follow the environment
The driver SHALL provide the configuration directory, which is `UC_CONFIG_HOME` or else the
current directory, and the data directory, which is `UC_DATA_HOME` or else the configuration
directory.

#### Scenario: On the Remote
- **WHEN** a driver is started with `UC_CONFIG_HOME=/data/config`
- **THEN** its configuration directory is `/data/config`
