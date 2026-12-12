//! The settings a driver takes from environment variables.

use std::net::IpAddr;
use std::time::Duration;

use crate::{Error, MessageTracing};

/// The address to listen on. Set by the Remote for a driver it runs.
const INTERFACE: &str = "UC_INTEGRATION_INTERFACE";
/// The port to listen on. Set by the Remote for a driver it runs.
const PORT: &str = "UC_INTEGRATION_HTTP_PORT";
/// Which messages to trace: `in`, `out` or `all`.
const MSG_TRACING: &str = "UC_API_MSG_TRACING";
/// `true` or `1`: do not advertise the driver with mDNS.
const DISABLE_MDNS: &str = "UC_DISABLE_MDNS_PUBLISH";
/// The host name to advertise with mDNS.
const MDNS_HOSTNAME: &str = "UC_MDNS_LOCAL_HOSTNAME";
/// How long a setup may take, in seconds. `0`: no limit.
const SETUP_TIMEOUT: &str = "UC_SETUP_TIMEOUT";

/// What the environment says. `None`: it says nothing.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Environment {
    pub(crate) address: Option<IpAddr>,
    pub(crate) port: Option<u16>,
    pub(crate) tracing: Option<MessageTracing>,
    pub(crate) mdns_disabled: bool,
    // Read where the driver is advertised.
    #[cfg_attr(not(feature = "mdns"), allow(dead_code))]
    pub(crate) mdns_hostname: Option<String>,
    /// Zero: no limit.
    pub(crate) setup_timeout: Option<Duration>,
}

impl Environment {
    /// Reads the environment of the process.
    pub(crate) fn of_process() -> Result<Self, Error> {
        Self::read(|name| std::env::var(name).ok())
    }

    /// Reads the variables through `var`. An empty variable counts as not set.
    pub(crate) fn read(var: impl Fn(&str) -> Option<String>) -> Result<Self, Error> {
        let var = |name| var(name).filter(|value| !value.is_empty());
        fn invalid(name: &'static str, value: String) -> Error {
            Error::InvalidEnvironment { name, value }
        }

        let address = var(INTERFACE)
            .map(|value| value.parse().map_err(|_| invalid(INTERFACE, value)))
            .transpose()?;
        let port = var(PORT)
            .map(|value| value.parse().map_err(|_| invalid(PORT, value)))
            .transpose()?;
        let tracing = var(MSG_TRACING).map(|value| match value.as_str() {
            "in" => MessageTracing::Incoming,
            "out" => MessageTracing::Outgoing,
            "all" => MessageTracing::All,
            _ => MessageTracing::Off,
        });
        let mdns_disabled = var(DISABLE_MDNS).is_some_and(|v| v == "true" || v == "1");
        let setup_timeout = var(SETUP_TIMEOUT)
            .map(|value| match value.parse() {
                Ok(seconds) => Ok(Duration::from_secs(seconds)),
                Err(_) => Err(invalid(SETUP_TIMEOUT, value)),
            })
            .transpose()?;
        Ok(Self {
            address,
            port,
            tracing,
            mdns_disabled,
            mdns_hostname: var(MDNS_HOSTNAME),
            setup_timeout,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(vars: &[(&str, &str)]) -> Result<Environment, Error> {
        Environment::read(|name| {
            let var = vars.iter().find(|(n, _)| *n == name);
            var.map(|(_, value)| (*value).to_owned())
        })
    }

    #[test]
    fn nothing_set() {
        assert_eq!(read(&[]).unwrap(), Environment::default());
        // Empty counts as not set.
        let empty = [
            (PORT, ""),
            (INTERFACE, ""),
            (MSG_TRACING, ""),
            (MDNS_HOSTNAME, ""),
            (SETUP_TIMEOUT, ""),
        ];
        assert_eq!(read(&empty).unwrap(), Environment::default());
    }

    #[test]
    fn address_and_port() {
        let env = read(&[(INTERFACE, "127.0.0.1"), (PORT, "9321")]).unwrap();
        assert_eq!(env.address, Some("127.0.0.1".parse().unwrap()));
        assert_eq!(env.port, Some(9321));
        assert_eq!(
            read(&[(INTERFACE, "::1")]).unwrap().address,
            Some("::1".parse().unwrap())
        );

        let invalid = [
            (PORT, "abc"),
            (PORT, "70000"),
            (INTERFACE, "wlan0"),
            (SETUP_TIMEOUT, "5m"),
            (SETUP_TIMEOUT, "-1"),
        ];
        for (name, value) in invalid {
            let error = read(&[(name, value)]).unwrap_err();
            assert!(
                matches!(&error, Error::InvalidEnvironment { name: n, value: v } if *n == name && v == value),
                "{error}"
            );
            assert!(error.to_string().contains(name), "{error}");
        }
    }

    #[test]
    fn message_tracing() {
        let tracing = |value| read(&[(MSG_TRACING, value)]).unwrap().tracing;
        assert_eq!(tracing("in"), Some(MessageTracing::Incoming));
        assert_eq!(tracing("out"), Some(MessageTracing::Outgoing));
        assert_eq!(tracing("all"), Some(MessageTracing::All));
        assert_eq!(tracing("none"), Some(MessageTracing::Off));
    }

    #[test]
    fn mdns() {
        let disabled = |value| read(&[(DISABLE_MDNS, value)]).unwrap().mdns_disabled;
        assert!(disabled("true") && disabled("1"));
        assert!(!disabled("false") && !disabled("0") && !disabled("yes"));
        let env = read(&[(MDNS_HOSTNAME, "remote.local.")]).unwrap();
        assert_eq!(env.mdns_hostname.as_deref(), Some("remote.local."));
    }

    #[test]
    fn setup_timeout() {
        let timeout = |value| read(&[(SETUP_TIMEOUT, value)]).unwrap().setup_timeout;
        assert_eq!(timeout("600"), Some(Duration::from_secs(600)));
        assert_eq!(timeout("0"), Some(Duration::ZERO));
    }
}
