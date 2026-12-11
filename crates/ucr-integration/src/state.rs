//! Small public value types.

use uc_api::intg::DeviceState as WireDeviceState;

/// Whether the driver can reach the devices it controls.
///
/// The Remote shows a notification to the user while the state is [`Error`](Self::Error).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DeviceState {
    /// The driver is connected to its devices.
    Connected,
    /// The driver is connecting to its devices.
    Connecting,
    /// The driver is not connected: not set up yet, or it disconnected on purpose.
    Disconnected,
    /// The driver cannot reach its devices.
    Error,
}

impl DeviceState {
    pub(crate) fn wire(self) -> WireDeviceState {
        match self {
            Self::Connected => WireDeviceState::Connected,
            Self::Connecting => WireDeviceState::Connecting,
            Self::Disconnected => WireDeviceState::Disconnected,
            Self::Error => WireDeviceState::Error,
        }
    }
}

/// Which messages exchanged with a Remote are logged.
///
/// Traced messages are logged at debug level on the target `ucr_integration::msg`. Secrets in
/// them are replaced, see [`IntegrationBuilder::message_tracing`](crate::IntegrationBuilder::message_tracing).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum MessageTracing {
    /// No message is logged.
    #[default]
    Off,
    /// Messages received from a Remote are logged.
    Incoming,
    /// Messages sent to a Remote are logged.
    Outgoing,
    /// All messages are logged.
    All,
}

impl MessageTracing {
    pub(crate) fn incoming(self) -> bool {
        matches!(self, Self::Incoming | Self::All)
    }

    pub(crate) fn outgoing(self) -> bool {
        matches!(self, Self::Outgoing | Self::All)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_state_wire_values() {
        let wire = |state: DeviceState| serde_json::to_value(state.wire()).unwrap();
        assert_eq!(wire(DeviceState::Connected), "CONNECTED");
        assert_eq!(wire(DeviceState::Connecting), "CONNECTING");
        assert_eq!(wire(DeviceState::Disconnected), "DISCONNECTED");
        assert_eq!(wire(DeviceState::Error), "ERROR");
    }

    #[test]
    fn tracing_directions() {
        assert!(!MessageTracing::Off.incoming() && !MessageTracing::Off.outgoing());
        assert!(MessageTracing::Incoming.incoming() && !MessageTracing::Incoming.outgoing());
        assert!(!MessageTracing::Outgoing.incoming() && MessageTracing::Outgoing.outgoing());
        assert!(MessageTracing::All.incoming() && MessageTracing::All.outgoing());
    }
}
