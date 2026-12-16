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
/// The most the artwork cache may take, in units of 1,000,000 bytes. `0`: in memory.
#[cfg(feature = "artwork")]
const ARTWORK_CACHE_SIZE: &str = "UC_ARTWORK_CACHE_SIZE_MB";
/// The start of the artwork URLs.
#[cfg(feature = "artwork")]
const ARTWORK_BASE_URL: &str = "UC_ARTWORK_BASE_URL";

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
    #[cfg(feature = "artwork")]
    pub(crate) artwork_cache_size_mb: Option<u32>,
    /// Checked, without a slash at the end.
    #[cfg(feature = "artwork")]
    pub(crate) artwork_base_url: Option<String>,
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
        #[cfg(feature = "artwork")]
        let artwork_cache_size_mb = var(ARTWORK_CACHE_SIZE)
            .map(|value| {
                value
                    .parse()
                    .map_err(|_| invalid(ARTWORK_CACHE_SIZE, value))
            })
            .transpose()?;
        #[cfg(feature = "artwork")]
        let artwork_base_url = var(ARTWORK_BASE_URL)
            .map(|value| {
                crate::artwork::check_base(&value)
                    // Without the user information and query it may have.
                    .ok_or_else(|| invalid(ARTWORK_BASE_URL, crate::artwork::redacted(&value)))
            })
            .transpose()?;
        Ok(Self {
            address,
            port,
            tracing,
            mdns_disabled,
            mdns_hostname: var(MDNS_HOSTNAME),
            setup_timeout,
            #[cfg(feature = "artwork")]
            artwork_cache_size_mb,
            #[cfg(feature = "artwork")]
            artwork_base_url,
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

    #[cfg(feature = "artwork")]
    #[test]
    fn artwork() {
        let env = read(&[
            (ARTWORK_CACHE_SIZE, "20"),
            (ARTWORK_BASE_URL, "http://192.0.2.10:8080"),
        ]);
        let env = env.unwrap();
        assert_eq!(env.artwork_cache_size_mb, Some(20));
        assert_eq!(
            env.artwork_base_url.as_deref(),
            Some("http://192.0.2.10:8080")
        );
        let size = |value| {
            read(&[(ARTWORK_CACHE_SIZE, value)])
                .unwrap()
                .artwork_cache_size_mb
        };
        assert_eq!(size("0"), Some(0));
        assert_eq!(size(""), None);
        let base = |value| read(&[(ARTWORK_BASE_URL, value)]).unwrap().artwork_base_url;
        assert_eq!(base(""), None);
        assert_eq!(
            base("https://nas.example:8443/driver/").as_deref(),
            Some("https://nas.example:8443/driver")
        );

        for (name, value) in [
            (ARTWORK_CACHE_SIZE, "lots"),
            (ARTWORK_CACHE_SIZE, "-1"),
            (ARTWORK_CACHE_SIZE, "1.5"),
            (ARTWORK_BASE_URL, "ftp://192.0.2.10"),
            (ARTWORK_BASE_URL, "nas.example"),
            (ARTWORK_BASE_URL, "http://host/?q=1"),
        ] {
            let error = read(&[(name, value)]).unwrap_err();
            assert!(error.to_string().contains(name), "{error}");
        }
        // The error does not show user information.
        let error = read(&[(ARTWORK_BASE_URL, "http://user:pw@host/")]).unwrap_err();
        assert!(!error.to_string().contains("pw"), "{error}");
    }

    #[test]
    fn setup_timeout() {
        let timeout = |value| read(&[(SETUP_TIMEOUT, value)]).unwrap().setup_timeout;
        assert_eq!(timeout("600"), Some(Duration::from_secs(600)));
        assert_eq!(timeout("0"), Some(Duration::ZERO));
    }
}
