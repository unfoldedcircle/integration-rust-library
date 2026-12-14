//! Discovery through the avahi daemon of the machine, with the `avahi-browse` tool.

use std::collections::{BTreeMap, HashMap};
use std::net::IpAddr;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tracing::debug;

use super::{DiscoveryError, MdnsEvents, MdnsProvider, MdnsService};

/// How long the last output of the tool is waited for after it has ended.
const LAST_WORDS: Duration = Duration::from_millis(200);

/// Discovers with the avahi daemon of the machine, by running the `avahi-browse` tool of the
/// avahi utilities for as long as a browser lives.
///
/// It is the first provider the library tries. The machine's daemon already listens to the
/// network, so no second mDNS implementation runs next to it. If the tool is not installed,
/// or ends before it reports anything, for example because the daemon does not run or cannot
/// be reached, the library goes on to the next provider.
#[derive(Debug, Clone)]
pub struct AvahiBrowse {
    program: PathBuf,
}

impl AvahiBrowse {
    /// Runs `avahi-browse` as it is found in the `PATH`.
    pub fn new() -> Self {
        Self::with_program("avahi-browse")
    }

    /// Runs the tool at the given path.
    pub fn with_program(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
        }
    }
}

impl Default for AvahiBrowse {
    fn default() -> Self {
        Self::new()
    }
}

impl MdnsProvider for AvahiBrowse {
    fn browse(&self, service_type: &str, events: MdnsEvents) -> Result<(), DiscoveryError> {
        let child = Command::new(&self.program)
            // Lines for a program, with host, address, port and TXT record of each service,
            // and service types as they are on the network.
            .args(["--parsable", "--resolve", "--no-db-lookup", service_type])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Ends the tool when the browser is dropped.
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| {
                let program = self.program.display();
                DiscoveryError::Unavailable(format!("cannot run {program}: {error}"))
            })?;
        tokio::spawn(report(child, service_type.to_owned(), events));
        Ok(())
    }
}

/// Reports what the tool prints until nobody listens or the tool ends.
async fn report(mut child: Child, service_type: String, events: MdnsEvents) {
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return;
    };
    let mut lines = BufReader::new(stdout).lines();
    let mut errors = BufReader::new(stderr).lines();
    let mut services = Services::default();
    // What the tool said last about a problem.
    let mut complaint = None;
    let mut errors_open = true;
    let status = loop {
        tokio::select! {
            () = events.closed() => return,
            // The end of the tool, not the end of its output: another process may hold the
            // output open.
            status = child.wait() => break status,
            error = errors.next_line(), if errors_open => match error {
                Ok(Some(line)) if !line.trim().is_empty() => complaint = Some(line),
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => errors_open = false,
            },
            line = lines.next_line() => {
                let Ok(Some(line)) = line else {
                    break child.wait().await;
                };
                let listening = match services.line(&line, &service_type) {
                    Some(Change::Found(service)) => events.found(service).await,
                    Some(Change::Lost(name)) => events.lost(name).await,
                    None => true,
                };
                if !listening {
                    return;
                }
            }
        }
    };
    // What it said before it ended, if that has not been read yet.
    while errors_open {
        match tokio::time::timeout(LAST_WORDS, errors.next_line()).await {
            Ok(Ok(Some(line))) if !line.trim().is_empty() => complaint = Some(line),
            Ok(Ok(Some(_))) => {}
            _ => errors_open = false,
        }
    }
    let status = match status {
        Ok(status) => status.to_string(),
        Err(error) => error.to_string(),
    };
    let complaint = complaint.unwrap_or_default();
    debug!(status, complaint, "avahi-browse ended");
    let problem = format!("avahi-browse ended ({status}) {complaint}");
    events
        .failed(DiscoveryError::Failed(problem.trim_end().to_owned()))
        .await;
}

/// What a line of the tool means for a service as a whole.
#[derive(Debug, PartialEq, Eq)]
enum Change {
    Found(MdnsService),
    Lost(String),
}

/// What the tool has resolved of a service on one network interface with one IP version.
#[derive(Debug)]
struct Resolved {
    hostname: String,
    address: Option<IpAddr>,
    port: u16,
    properties: BTreeMap<String, String>,
}

/// The services the tool has reported. It reports a service once per interface and IP version
/// it is seen on; the library reports it once, with all its addresses.
#[derive(Debug, Default)]
struct Services {
    /// By instance name, then by interface and IP version.
    seen: HashMap<String, BTreeMap<(String, String), Resolved>>,
}

impl Services {
    /// Takes a line of the parsable output:
    ///
    /// ```text
    /// +;eth0;IPv4;Living\032room;_hue._tcp;local
    /// =;eth0;IPv4;Living\032room;_hue._tcp;local;bridge.local;192.168.1.20;443;"modelid=BSB002"
    /// -;eth0;IPv4;Living\032room;_hue._tcp;local
    /// ```
    fn line(&mut self, line: &str, service_type: &str) -> Option<Change> {
        // The TXT record is last and may contain the separator.
        let fields: Vec<&str> = line.splitn(10, ';').collect();
        let (&event, &interface, &protocol, &name) = (
            fields.first()?,
            fields.get(1)?,
            fields.get(2)?,
            fields.get(3)?,
        );
        let name = unescape(name);
        let seen_on = (interface.to_owned(), protocol.to_owned());
        match event {
            "=" => {
                let resolved = Resolved {
                    hostname: (*fields.get(6)?).to_owned(),
                    address: fields.get(7)?.parse().ok(),
                    port: fields.get(8)?.parse().ok()?,
                    properties: txt_record(fields.get(9).copied().unwrap_or_default()),
                };
                self.seen
                    .entry(name.clone())
                    .or_default()
                    .insert(seen_on, resolved);
            }
            "-" => {
                let on = self.seen.get_mut(&name)?;
                on.remove(&seen_on)?;
                if on.is_empty() {
                    self.seen.remove(&name);
                    return Some(Change::Lost(name));
                }
            }
            // `+` announces a service that is resolved next.
            _ => return None,
        }
        let on = self.seen.get(&name)?;
        let first = on.values().next()?;
        let mut service =
            MdnsService::new(name, service_type).with_host(&first.hostname, first.port);
        service.properties = first.properties.clone();
        let addresses = on.values().filter_map(|resolved| resolved.address);
        Some(Change::Found(
            addresses.fold(service, MdnsService::with_address),
        ))
    }
}

/// The bytes of a text in which a backslash is followed by a byte as three decimal digits
/// (`\032` is a space) or by the character it protects.
fn unescape_bytes(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let rest = &bytes[i + 1..];
        let decimal = rest
            .get(..3)
            .filter(|digits| digits.iter().all(u8::is_ascii_digit));
        match (bytes[i], decimal, rest.first()) {
            (b'\\', Some(digits), _) => {
                let value = digits
                    .iter()
                    .fold(0_u32, |value, d| value * 10 + u32::from(d - b'0'));
                // A value that is no byte stays as it is written.
                match u8::try_from(value) {
                    Ok(byte) => out.push(byte),
                    Err(_) => out.extend_from_slice(&bytes[i..i + 4]),
                }
                i += 4;
            }
            (b'\\', None, Some(&protected)) => {
                out.push(protected);
                i += 2;
            }
            (byte, _, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    out
}

fn unescape(text: &str) -> String {
    String::from_utf8_lossy(&unescape_bytes(text)).into_owned()
}

/// The properties of a TXT record as the tool prints it: `"key=value" "flag" "other=1"`.
fn txt_record(text: &str) -> BTreeMap<String, String> {
    let mut properties = BTreeMap::new();
    let mut rest = text;
    while let Some(start) = rest.find('"') {
        let quoted = &rest[start + 1..];
        // The closing quote is the first one that no backslash protects.
        let mut end = None;
        let mut protected = false;
        for (index, c) in quoted.char_indices() {
            match c {
                '"' if !protected => {
                    end = Some(index);
                    break;
                }
                '\\' if !protected => protected = true,
                _ => protected = false,
            }
        }
        let Some(end) = end else { break };
        let entry = unescape(&quoted[..end]);
        let (key, value) = entry.split_once('=').unwrap_or((&entry, ""));
        if !key.is_empty() {
            properties.insert(key.to_owned(), value.to_owned());
        }
        rest = &quoted[end + 1..];
    }
    properties
}

#[cfg(test)]
mod tests {
    use super::*;

    const TYPE: &str = "_hue._tcp";

    fn address(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn names_and_txt_records_are_unescaped() {
        assert_eq!(unescape(r"Living\032room"), "Living room");
        assert_eq!(unescape(r"K\195\188che\.1\\2"), r"Küche.1\2");
        assert_eq!(unescape(r"semi\059colon"), "semi;colon");
        assert_eq!(unescape(r"end\"), r"end\");
        assert_eq!(unescape(r"\999"), r"\999");

        let record =
            txt_record(r#""modelid=BSB002" "flag" "path=/a;b" "q=say \"hi\"" "empty=" "=x""#);
        let expected = [
            ("empty", ""),
            ("flag", ""),
            ("modelid", "BSB002"),
            ("path", "/a;b"),
            ("q", r#"say "hi""#),
        ];
        let expected = expected.map(|(k, v)| (k.to_owned(), v.to_owned()));
        assert_eq!(record, BTreeMap::from(expected));
        assert_eq!(txt_record(""), BTreeMap::new());
        assert_eq!(txt_record(r#""unterminated"#), BTreeMap::new());
    }

    #[test]
    fn a_service_is_reported_once_with_all_its_addresses() {
        let mut services = Services::default();
        assert_eq!(
            services.line(r"+;eth0;IPv4;Living\032room;_hue._tcp;local", TYPE),
            None
        );
        let v4 = r#"=;eth0;IPv4;Living\032room;_hue._tcp;local;bridge.local;192.168.1.20;443;"modelid=BSB002" "bridgeid=001788fffe""#;
        let bridge = MdnsService::new("Living room", TYPE)
            .with_host("bridge.local", 443)
            .with_property("modelid", "BSB002")
            .with_property("bridgeid", "001788fffe");
        let found = services.line(v4, TYPE);
        assert_eq!(
            found,
            Some(Change::Found(
                bridge.clone().with_address(address("192.168.1.20"))
            ))
        );

        let v6 =
            r"=;eth0;IPv6;Living\032room;_hue._tcp;local;bridge.local;fe80::217:88ff:fe00:1;443;";
        let both = bridge
            .clone()
            .with_address(address("192.168.1.20"))
            .with_address(address("fe80::217:88ff:fe00:1"));
        assert_eq!(services.line(v6, TYPE), Some(Change::Found(both)));

        // Gone on one of the two: still there, with the address that is left.
        let gone_v4 = r"-;eth0;IPv4;Living\032room;_hue._tcp;local";
        let left = bridge.with_address(address("fe80::217:88ff:fe00:1"));
        let Some(Change::Found(found)) = services.line(gone_v4, TYPE) else {
            panic!("the service is still there");
        };
        assert_eq!(found.addresses, left.addresses);
        assert_eq!(services.line(gone_v4, TYPE), None);
        let gone_v6 = r"-;eth0;IPv6;Living\032room;_hue._tcp;local";
        assert_eq!(
            services.line(gone_v6, TYPE),
            Some(Change::Lost("Living room".into()))
        );
        assert_eq!(services.line(gone_v6, TYPE), None);
    }

    #[test]
    fn lines_that_are_not_understood_are_ignored() {
        let mut services = Services::default();
        for line in [
            "",
            "Failed to create client object: Daemon not running",
            "=;eth0;IPv4;Name",
            "=;eth0;IPv4;Name;_hue._tcp;local;host.local;192.168.1.2;no-port;",
            "-;eth0;IPv4;Unknown;_hue._tcp;local",
        ] {
            assert_eq!(services.line(line, TYPE), None, "{line}");
        }
        // An address that cannot be read does not hide the service.
        let line = "=;eth0;IPv4;Name;_hue._tcp;local;host.local;not-an-address;80;";
        let service = MdnsService::new("Name", TYPE).with_host("host.local", 80);
        assert_eq!(services.line(line, TYPE), Some(Change::Found(service)));
    }

    mod properties {
        use proptest::prelude::*;

        use super::*;

        /// A line of the tool, or something like it: its fields with escapes, quotes and the
        /// separator in random places.
        fn line() -> impl Strategy<Value = String> {
            let piece = prop_oneof![
                Just(";".to_owned()),
                Just("\\".to_owned()),
                Just("\"".to_owned()),
                "\\\\[0-9]{0,3}",
                "[=+-]",
                ".{0,12}",
            ];
            let text = prop::collection::vec(piece, 0..12).prop_map(|pieces| pieces.concat());
            // An event and its fields, so that the resolved and removed services are read too.
            let fields = (
                prop::sample::select(vec!["+", "=", "-"]),
                prop::collection::vec(text.clone(), 0..11),
            )
                .prop_map(|(event, fields)| format!("{event};{}", fields.join(";")));
            prop_oneof![text, fields]
        }

        proptest! {
            /// Names and TXT records come from any device on the network: whatever the tool
            /// prints, the parser does not panic.
            #[test]
            fn any_line_is_read_without_a_panic(lines in prop::collection::vec(line(), 1..8)) {
                let mut services = Services::default();
                for line in &lines {
                    services.line(line, TYPE);
                    unescape(line);
                    txt_record(line);
                }
            }
        }
    }
}
