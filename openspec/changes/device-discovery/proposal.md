# Proposal

## Why

Most drivers have to find their devices in the local network, during setup to offer them to
the user and afterwards to follow a device whose address changes. The library has nothing for
it, so each driver brings an mDNS crate of its own. That fixes the implementation in every
driver, while the right one depends on where the driver runs: on the Remote and on most Linux
systems the avahi daemon already listens to the network, and the Remote is planned to offer
discovery through the Integration API.

## What Changes

- New module `ucr_integration::discovery`: a driver describes what it looks for
  (`MdnsQuery`: a service type, optionally patterns for the name and the properties) and gets
  the services once (`Discovery::find`) or as they come and go (`Discovery::browse`,
  `MdnsBrowser`, `MdnsEvent`, `MdnsService`).
- Who discovers is a provider behind the public trait `MdnsProvider`. Two come with the
  library: `AvahiBrowse`, which runs the `avahi-browse` tool, and `InProcessMdns` (feature
  `mdns`), which uses the `mdns-sd` crate. By default `avahi-browse` is tried first and mDNS
  in the process is used where it does not work.
  `IntegrationBuilder::mdns_discovery` sets another provider.
- `IntegrationHandle::discovery` and `SetupContext::discovery` give a driver and its setup
  flow the discovery.

Not in this change: SSDP and other protocols; discovery by the Remote, which the Integration
API does not have yet; a provider for the mDNS advertisement of the driver, which stays with
`mdns-sd`.

## Capabilities

### New Capabilities

- `device-discovery`: finding the devices of a driver in the local network.

### Modified Capabilities

None.

## Impact

- Integration API: no messages. Nothing depends on the version of a Remote.
- No new crates. `tokio` gets its features `process` and `io-util`, for running the tool.
- `avahi-browse` is part of the avahi utilities and has to be installed for the first
  provider; without it the library falls back.
- Additive.
