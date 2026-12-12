# mdns-advertisement Specification

## Purpose

Lets a Remote find a driver that runs on another machine in the local network.

## Requirements

### Requirement: A running driver advertises itself
While the driver serves Remotes, it SHALL advertise the mDNS service `_uc-integration._tcp`
with its driver id as instance name, the port it listens on, and a TXT record with `name` (the
English name of the driver), `developer`, `ver` (the driver version), `ver_api` and `pwd`
(`true` if a token is configured). When it shuts down it SHALL withdraw the advertisement.

#### Scenario: Discovery
- **WHEN** a driver with the id `my-driver` runs on port 9090
- **THEN** a browser for `_uc-integration._tcp` finds the instance `my-driver` on port 9090 with the driver's name and version in its TXT record

### Requirement: Advertising can be switched off
The driver SHALL NOT advertise itself when `UC_DISABLE_MDNS_PUBLISH` is `true` or `1`, when
the driver switches it off in code, or when the library is built without the `mdns` feature. A
setting in code SHALL take precedence over the environment variable.

#### Scenario: On the Remote
- **WHEN** a driver is started with `UC_DISABLE_MDNS_PUBLISH=true`
- **THEN** it does not advertise itself

### Requirement: A failure to advertise does not stop the driver
When the advertisement cannot be published, the driver SHALL log a warning and serve Remotes
all the same.

#### Scenario: No multicast
- **WHEN** the mDNS service cannot be registered on the machine
- **THEN** the driver runs and a Remote can connect to it by address

### Requirement: The advertisement names the secure listener
A driver that serves plain and secure WebSocket SHALL advertise the port of the plain listener
and add the TXT record `wss_port` with the port of the secure one. A driver that serves secure
WebSocket only SHALL advertise the port of the secure listener and add the TXT record
`wss=true`. A driver without a secure listener SHALL add neither record.

#### Scenario: Both listeners
- **WHEN** a driver serves plain WebSocket on port 9090 and secure WebSocket on port 9443
- **THEN** it is advertised on port 9090 with `wss_port=9443`

#### Scenario: Secure only
- **WHEN** a driver serves secure WebSocket only, on port 9443
- **THEN** it is advertised on port 9443 with `wss=true`

### Requirement: Long TXT values are cut
A value of the TXT record whose entry `key=value` would have more than 255 bytes SHALL be cut,
at a character boundary, to fit, and the driver SHALL log a warning.

#### Scenario: A long driver name
- **WHEN** a driver whose name has 300 characters is advertised
- **THEN** the advertisement is published with the name cut to fit
