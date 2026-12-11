//! Small public value types.

use uc_api::intg::DeviceState as WireDeviceState;

/// The state of the driver as a whole, as a Remote sees it. It is
/// [`Connected`](Self::Connected) unless the driver sets another state.
///
/// It is not the state of a device: a driver with several devices reports whether a device
/// can be used through the [connection](crate::DeviceConnection) of that device, which
/// shows in the state of its entities. The Remote shows a notification to the user while
/// the state is [`Error`](Self::Error), and may stop talking to a driver that is in error
/// or disconnected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DeviceState {
    /// The driver works. This is the state of a driver that sets none.
    Connected,
    /// The driver is getting ready to work.
    Connecting,
    /// The driver does not work at the moment, on purpose.
    Disconnected,
    /// The driver cannot work.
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
