# device-discovery Specification

## Purpose

Lets a driver find its devices in the local network and follow them when their address
changes, without tying the driver to one implementation of discovery.

## Requirements

### Requirement: A driver finds services by type and pattern
A driver SHALL be able to look for the mDNS services of a service type, optionally only those
whose instance name and whose properties match patterns. A pattern SHALL be compared without
regard to case and MAY contain `*` for any text and `?` for one character. A found service
SHALL be given with its instance name, service type, host name, port, addresses and
properties.

#### Scenario: Devices for a setup
- **WHEN** a setup flow looks for `_hue._tcp` for two seconds and two devices answer
- **THEN** it gets both services, sorted by name, with their addresses and properties

#### Scenario: A property pattern
- **WHEN** a driver looks for services whose property `modelid` matches `bsb*` and a device has `modelid=BSB002` and another `modelid=LCT015`
- **THEN** only the first is reported

### Requirement: A driver follows services while it runs
A driver SHALL be able to keep a browser open that reports a service when it is found, again
when it changes, and when it is gone. A service that changes so that it does not match the
query anymore SHALL be reported as gone. Ending the browser SHALL end the discovery behind it.

#### Scenario: A new address
- **WHEN** a device that was found gets another address
- **THEN** the browser reports the service again with the new address

#### Scenario: The browser is dropped
- **WHEN** a driver drops a browser that discovers with the `avahi-browse` tool
- **THEN** the tool is ended

### Requirement: Who discovers can be exchanged
Discovery SHALL be done by a provider behind a public interface, and a driver SHALL be able to
set its own. Without one the library SHALL try the avahi daemon of the machine through the
`avahi-browse` tool first and SHALL use mDNS in the process, if the library is built with the
`mdns` feature, when the tool cannot be run or ends before it has reported anything. A
provider that has reported something SHALL NOT be replaced when it fails later; the failure
SHALL be reported to the driver.

#### Scenario: No avahi
- **WHEN** a driver discovers on a machine without `avahi-browse`
- **THEN** the services are found with mDNS in the process

#### Scenario: The daemon cannot be reached
- **WHEN** `avahi-browse` ends at once because it cannot reach the avahi daemon
- **THEN** the services are found with mDNS in the process

#### Scenario: Nothing works
- **WHEN** no provider can discover
- **THEN** the driver gets an error that says why the last one could not, and the driver keeps running

### Requirement: Discovery is bounded
At most 32 events SHALL wait for a driver that does not read its browser; a provider SHALL wait
then instead of collecting more. Output of the `avahi-browse` tool that the library does not
understand SHALL be ignored.

#### Scenario: A slow driver
- **WHEN** a driver does not read its browser while many services appear
- **THEN** the memory the discovery uses does not grow beyond the waiting events
