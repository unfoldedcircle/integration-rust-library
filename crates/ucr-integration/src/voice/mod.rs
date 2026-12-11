//! Voice commands: audio from the microphone of a Remote, and what a voice assistant answers.
//!
//! A driver adds a voice assistant entity with a [`VoiceHandler`]
//! ([`IntegrationHandle::add_voice_assistant`](crate::IntegrationHandle::add_voice_assistant)).
//! When the user holds the voice button of the Remote, the handler is called with a
//! [`VoiceSession`], from which it reads the audio and through which it reports the answers.

mod session;

use std::fmt;

pub(crate) use self::session::{
    AudioItem, ErasedVoiceHandler, VoiceLink, VoiceReport, erase, spawn,
};
pub use self::session::{VoiceHandler, VoiceSession};
use crate::entity::VoiceAssistantFeature;

/// The format of the audio of a voice session: uncompressed PCM samples.
///
/// The default is what a Remote sends unless the entity asks for something else: one channel,
/// 16000 samples per second, 16-bit signed samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct AudioConfig {
    /// The number of channels: 1 or 2.
    pub channels: u8,
    /// The number of samples per second.
    pub sample_rate: u32,
    /// The format of a sample.
    pub sample_format: SampleFormat,
}

impl AudioConfig {
    /// An audio format.
    pub fn new(channels: u8, sample_rate: u32, sample_format: SampleFormat) -> Self {
        Self {
            channels,
            sample_rate,
            sample_format,
        }
    }
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self::new(1, 16000, SampleFormat::I16)
    }
}

/// The format of one audio sample, in the byte order of the Remote (little endian).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SampleFormat {
    /// 8 bits, signed.
    I8,
    /// 16 bits, signed.
    I16,
    /// 32 bits, signed.
    I32,
    /// 8 bits, unsigned.
    U8,
    /// 16 bits, unsigned.
    U16,
    /// 32 bits, unsigned.
    U32,
    /// 32-bit floating point.
    F32,
}

impl SampleFormat {
    const ALL: [Self; 7] = [
        Self::I8,
        Self::I16,
        Self::I32,
        Self::U8,
        Self::U16,
        Self::U32,
        Self::F32,
    ];

    /// The name of the format in JSON messages.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::I8 => "I8",
            Self::I16 => "I16",
            Self::I32 => "I32",
            Self::U8 => "U8",
            Self::U16 => "U16",
            Self::U32 => "U32",
            Self::F32 => "F32",
        }
    }

    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.name() == name)
    }
}

/// A way to use a voice assistant that the user can choose, for example a language or a
/// processing pipeline. The Remote sends the id of the chosen profile with a voice command.
///
/// ```
/// use ucr_integration::entity::VoiceAssistantFeature;
/// use ucr_integration::voice::VoiceProfile;
///
/// let profile = VoiceProfile::new("de-local", "Deutsch, lokal")
///     .language("de")
///     .features([VoiceAssistantFeature::Transcription]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceProfile {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) language: Option<String>,
    pub(crate) features: Option<Vec<VoiceAssistantFeature>>,
}

impl VoiceProfile {
    /// A profile with an id and a name for the user.
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            language: None,
            features: None,
        }
    }

    /// Sets the language the profile recognizes, as a language code such as `de` or `en_US`.
    #[must_use]
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = Some(language.into());
        self
    }

    /// Sets the features of the profile, if they differ from the features of the entity.
    #[must_use]
    pub fn features(mut self, features: impl IntoIterator<Item = VoiceAssistantFeature>) -> Self {
        self.features = Some(features.into_iter().collect());
        self
    }
}

/// The reason a voice command failed, as the Remote tells it to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum VoiceErrorKind {
    /// The voice assistant cannot be reached.
    ServiceUnavailable,
    /// The audio cannot be used.
    InvalidAudio,
    /// No speech was recognized in the audio.
    NoTextRecognized,
    /// The assistant understood the words but could not act on them.
    IntentFailed,
    /// The spoken answer could not be produced.
    TtsFailed,
    /// The assistant did not answer in time.
    Timeout,
    /// Any other failure.
    Unexpected,
    /// The session was ended: the Remote disconnected, or the library ended it after an error.
    Aborted,
}

/// Why a voice command failed: a [kind](VoiceErrorKind) and a message.
///
/// A [`VoiceHandler`] returns it to end the session with an error, which the Remote shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceError {
    kind: VoiceErrorKind,
    message: String,
}

impl VoiceError {
    fn new(kind: VoiceErrorKind, message: impl Into<String>) -> Self {
        let message = message.into();
        Self { kind, message }
    }

    /// The voice assistant cannot be reached.
    pub fn service_unavailable(message: impl Into<String>) -> Self {
        Self::new(VoiceErrorKind::ServiceUnavailable, message)
    }

    /// The audio cannot be used.
    pub fn invalid_audio(message: impl Into<String>) -> Self {
        Self::new(VoiceErrorKind::InvalidAudio, message)
    }

    /// No speech was recognized in the audio.
    pub fn no_text_recognized(message: impl Into<String>) -> Self {
        Self::new(VoiceErrorKind::NoTextRecognized, message)
    }

    /// The assistant understood the words but could not act on them.
    pub fn intent_failed(message: impl Into<String>) -> Self {
        Self::new(VoiceErrorKind::IntentFailed, message)
    }

    /// The spoken answer could not be produced.
    pub fn tts_failed(message: impl Into<String>) -> Self {
        Self::new(VoiceErrorKind::TtsFailed, message)
    }

    /// The assistant did not answer in time.
    pub fn timeout(message: impl Into<String>) -> Self {
        Self::new(VoiceErrorKind::Timeout, message)
    }

    /// Any other failure.
    pub fn unexpected(message: impl Into<String>) -> Self {
        Self::new(VoiceErrorKind::Unexpected, message)
    }

    /// The session was ended. The calls of a [`VoiceSession`] fail with this error once the
    /// Remote is gone or the library has ended the session.
    pub fn aborted() -> Self {
        Self::new(VoiceErrorKind::Aborted, "the voice session was ended")
    }

    /// The reason.
    pub fn kind(&self) -> VoiceErrorKind {
        self.kind
    }

    /// The message.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for VoiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for VoiceError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_audio_is_what_a_remote_sends() {
        assert_eq!(
            AudioConfig::default(),
            AudioConfig::new(1, 16000, SampleFormat::I16)
        );
    }

    #[test]
    fn sample_formats_have_their_wire_names() {
        for format in SampleFormat::ALL {
            assert_eq!(SampleFormat::named(format.name()), Some(format));
        }
        assert_eq!(SampleFormat::I16.name(), "I16");
        assert_eq!(SampleFormat::named("i16"), None);
    }

    #[test]
    fn errors_have_a_kind_and_a_message() {
        let cases = [
            (
                VoiceError::service_unavailable("m"),
                VoiceErrorKind::ServiceUnavailable,
            ),
            (VoiceError::invalid_audio("m"), VoiceErrorKind::InvalidAudio),
            (
                VoiceError::no_text_recognized("m"),
                VoiceErrorKind::NoTextRecognized,
            ),
            (VoiceError::intent_failed("m"), VoiceErrorKind::IntentFailed),
            (VoiceError::tts_failed("m"), VoiceErrorKind::TtsFailed),
            (VoiceError::timeout("m"), VoiceErrorKind::Timeout),
            (VoiceError::unexpected("m"), VoiceErrorKind::Unexpected),
        ];
        for (error, kind) in cases {
            assert_eq!(error.kind(), kind);
            assert_eq!(error.message(), "m");
            assert_eq!(error.to_string(), "m");
        }
        assert_eq!(VoiceError::aborted().kind(), VoiceErrorKind::Aborted);
    }
}
