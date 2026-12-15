//! Why a setup failed.

use std::fmt;

use crate::Text;

/// The reason a setup failed, as the Remote tells it to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SetupErrorKind {
    /// The device or service could not be found.
    NotFound,
    /// The device or service could not be reached.
    ConnectionRefused,
    /// The device or service rejected the credentials or the pairing.
    AuthorizationError,
    /// The device or service did not answer in time.
    Timeout,
    /// What the user entered cannot be used.
    InvalidInput,
    /// The driver is set up already and this was not a reconfiguration.
    AlreadyConfigured,
    /// The driver does not support what was asked for, for example a reconfiguration.
    NotSupported,
    /// The setup was aborted: by the user, by the Remote, or because the Remote disconnected.
    Aborted,
    /// Any other reason. The message says what happened.
    Other,
}

/// Why a setup failed: a [kind](SetupErrorKind) and optionally a message for the user.
///
/// A [`SetupFlow`](super::SetupFlow) returns it to end the setup with an error. The Remote
/// shows the message next to its own text for the kind.
///
/// ```
/// use ucr_integration::setup::{SetupError, SetupErrorKind};
/// use ucr_integration::Text;
///
/// let error = SetupError::not_found("No hub answered on the network.");
/// assert_eq!(error.kind(), SetupErrorKind::NotFound);
///
/// // A message in several languages.
/// let error = SetupError::timeout(Text::en("The hub did not answer.").with("de", "Keine Antwort."));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupError {
    kind: SetupErrorKind,
    message: Option<Text>,
}

impl SetupError {
    pub(crate) fn new(kind: SetupErrorKind, message: impl Into<Text>) -> Self {
        Self {
            kind,
            message: Some(message.into()),
        }
    }

    /// The device or service could not be found.
    pub fn not_found(message: impl Into<Text>) -> Self {
        Self::new(SetupErrorKind::NotFound, message)
    }

    /// The device or service could not be reached.
    pub fn connection_refused(message: impl Into<Text>) -> Self {
        Self::new(SetupErrorKind::ConnectionRefused, message)
    }

    /// The device or service rejected the credentials or the pairing.
    pub fn authorization(message: impl Into<Text>) -> Self {
        Self::new(SetupErrorKind::AuthorizationError, message)
    }

    /// The device or service did not answer in time.
    pub fn timeout(message: impl Into<Text>) -> Self {
        Self::new(SetupErrorKind::Timeout, message)
    }

    /// What the user entered cannot be used. To let the user correct it instead of ending the
    /// setup, use [`SetupContext::ask_again`](super::SetupContext::ask_again).
    pub fn invalid_input(message: impl Into<Text>) -> Self {
        Self::new(SetupErrorKind::InvalidInput, message)
    }

    /// The driver is set up already and this was not a reconfiguration.
    pub fn already_configured() -> Self {
        SetupErrorKind::AlreadyConfigured.into()
    }

    /// The driver does not support what was asked for.
    pub fn not_supported() -> Self {
        SetupErrorKind::NotSupported.into()
    }

    /// The setup was aborted. The questions of a [`SetupContext`](super::SetupContext) fail
    /// with this error once the user or the Remote has ended the setup.
    pub fn aborted() -> Self {
        SetupErrorKind::Aborted.into()
    }

    /// Any other reason, with a message that says what happened.
    pub fn other(message: impl Into<Text>) -> Self {
        Self::new(SetupErrorKind::Other, message)
    }

    /// The reason.
    pub fn kind(&self) -> SetupErrorKind {
        self.kind
    }

    /// The message for the user, if there is one.
    pub fn message(&self) -> Option<&Text> {
        self.message.as_ref()
    }
}

impl From<SetupErrorKind> for SetupError {
    fn from(kind: SetupErrorKind) -> Self {
        Self {
            kind,
            message: None,
        }
    }
}

/// An error of the library ends a setup as [`SetupErrorKind::Other`], so that a flow can use
/// `?` on calls of the handles.
impl From<crate::Error> for SetupError {
    fn from(error: crate::Error) -> Self {
        Self::other(error.to_string())
    }
}

impl fmt::Display for SetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.kind {
            SetupErrorKind::NotFound => "not found",
            SetupErrorKind::ConnectionRefused => "connection refused",
            SetupErrorKind::AuthorizationError => "authorization error",
            SetupErrorKind::Timeout => "timeout",
            SetupErrorKind::InvalidInput => "invalid input",
            SetupErrorKind::AlreadyConfigured => "already configured",
            SetupErrorKind::NotSupported => "not supported",
            SetupErrorKind::Aborted => "aborted",
            SetupErrorKind::Other => "setup failed",
        };
        // English, or else any language.
        let message = self.message.as_ref().and_then(Text::any);
        match message {
            Some(message) => write!(f, "{kind}: {message}"),
            None => f.write_str(kind),
        }
    }
}

impl std::error::Error for SetupError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_messages() {
        let cases = [
            (
                SetupError::not_found("a"),
                SetupErrorKind::NotFound,
                "not found: a",
            ),
            (
                SetupError::connection_refused("a"),
                SetupErrorKind::ConnectionRefused,
                "connection refused: a",
            ),
            (
                SetupError::authorization("a"),
                SetupErrorKind::AuthorizationError,
                "authorization error: a",
            ),
            (
                SetupError::timeout("a"),
                SetupErrorKind::Timeout,
                "timeout: a",
            ),
            (
                SetupError::invalid_input("a"),
                SetupErrorKind::InvalidInput,
                "invalid input: a",
            ),
            (
                SetupError::other("a"),
                SetupErrorKind::Other,
                "setup failed: a",
            ),
            (
                SetupError::already_configured(),
                SetupErrorKind::AlreadyConfigured,
                "already configured",
            ),
            (
                SetupError::not_supported(),
                SetupErrorKind::NotSupported,
                "not supported",
            ),
            (SetupError::aborted(), SetupErrorKind::Aborted, "aborted"),
        ];
        for (error, kind, text) in cases {
            assert_eq!(error.kind(), kind);
            assert_eq!(error.to_string(), text);
        }
        assert_eq!(SetupError::aborted().message(), None);
        assert_eq!(SetupError::other("a").message(), Some(&Text::en("a")));
    }

    #[test]
    fn a_message_without_english_is_displayed() {
        let error = SetupError::timeout(Text::default().with("de", "Keine Antwort"));
        assert_eq!(error.to_string(), "timeout: Keine Antwort");
    }

    #[test]
    fn a_library_error_is_another_reason() {
        let error = SetupError::from(crate::Error::Stopped);
        assert_eq!(error.kind(), SetupErrorKind::Other);
        assert_eq!(
            error.to_string(),
            "setup failed: the integration has stopped"
        );
    }
}
