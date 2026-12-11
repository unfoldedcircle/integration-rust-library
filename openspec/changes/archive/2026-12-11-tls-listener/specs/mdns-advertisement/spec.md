# Spec Delta

## ADDED Requirements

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
