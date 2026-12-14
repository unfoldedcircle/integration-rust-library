//! The voice assistant entity.

use serde_json::{Map, Value, json};

use super::{CommandError, Entity, EntityKind, STATE, UNAVAILABLE, UNKNOWN, rules, sealed};
use crate::Text;
use crate::voice::{AudioConfig, VoiceProfile};

/// A voice assistant, or a device that takes voice commands. The user speaks into the Remote
/// while holding its voice button, and the driver receives the audio.
///
/// Add it with
/// [`IntegrationHandle::add_voice_assistant`](crate::IntegrationHandle::add_voice_assistant)
/// and a [`VoiceHandler`](crate::voice::VoiceHandler).
///
/// ```
/// use ucr_integration::entity::{VoiceAssistant, VoiceAssistantFeature, VoiceAssistantState};
/// use ucr_integration::voice::{AudioConfig, SampleFormat, VoiceProfile};
///
/// let assistant = VoiceAssistant::entity("voice.home", "Home assistant")
///     .with_features([VoiceAssistantFeature::Transcription, VoiceAssistantFeature::ResponseText])
///     .with_audio(AudioConfig::new(1, 16000, SampleFormat::I16))
///     .with_profiles([VoiceProfile::new("en", "English"), VoiceProfile::new("de", "Deutsch")])
///     .with_preferred_profile("en")
///     .with_attributes(VoiceAssistantState::On);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct VoiceAssistant;

impl VoiceAssistant {
    /// Defines a voice assistant entity.
    ///
    /// `id` identifies the entity in the driver and must not change, because the Remote stores
    /// it for every entity the user configured.
    pub fn entity(id: impl Into<String>, name: impl Into<Text>) -> Entity<VoiceAssistant> {
        Entity::new(uc_api::EntityType::VoiceAssistant.as_ref(), id, name)
    }
}

impl Entity<VoiceAssistant> {
    /// Sets what the assistant reports back, replacing the features set before. Without
    /// features a voice command is sent and its result is only seen or heard on the device.
    #[must_use]
    pub fn with_features(
        mut self,
        features: impl IntoIterator<Item = VoiceAssistantFeature>,
    ) -> Self {
        self.def.features = features.into_iter().map(|f| f.name()).collect();
        self
    }

    /// Sets the audio format the driver wants: 1 or 2 channels, and a sample rate of 8000,
    /// 11025, 16000, 22050, 24000, 44100 or 48000 Hz. A Remote that cannot provide it sends the
    /// default format; the format of a session is the one of
    /// [`VoiceSession::audio`](crate::voice::VoiceSession::audio).
    #[must_use]
    pub fn with_audio(mut self, audio: AudioConfig) -> Self {
        let option = uc_api::VoiceAssistantOptionField::AudioCfg
            .as_ref()
            .to_owned();
        let audio = json!({
            "channels": audio.channels,
            "sample_rate": audio.sample_rate,
            "sample_format": audio.sample_format.name(),
        });
        self.def.options.insert(option, audio);
        self
    }

    /// Sets the profiles the user can choose from. A name has 1 to 50 characters.
    #[must_use]
    pub fn with_profiles(mut self, profiles: impl IntoIterator<Item = VoiceProfile>) -> Self {
        let profile = |profile: VoiceProfile| {
            let mut json = json!({ "id": profile.id, "name": profile.name });
            if let Some(language) = profile.language {
                json["language"] = language.into();
            }
            if let Some(features) = profile.features {
                json["features"] = features.into_iter().map(|f| f.name()).collect();
            }
            json
        };
        let option = uc_api::VoiceAssistantOptionField::Profiles
            .as_ref()
            .to_owned();
        let profiles: Vec<Value> = profiles.into_iter().map(profile).collect();
        self.def.options.insert(option, profiles.into());
        self
    }

    /// Sets the profile that is used unless the user chooses another, by its id.
    #[must_use]
    pub fn with_preferred_profile(mut self, id: impl Into<String>) -> Self {
        let option = uc_api::VoiceAssistantOptionField::PreferredProfile.as_ref();
        self.def.options.insert(option.to_owned(), id.into().into());
        self
    }
}

/// What a voice assistant reports back about a voice command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum VoiceAssistantFeature {
    /// The words it understood.
    Transcription,
    /// A text about what it did.
    ResponseText,
    /// A spoken answer about what it did.
    ResponseSpeech,
}

impl VoiceAssistantFeature {
    pub(crate) fn name(self) -> String {
        let feature = match self {
            Self::Transcription => uc_api::VoiceAssistantFeature::Transcription,
            Self::ResponseText => uc_api::VoiceAssistantFeature::ResponseText,
            Self::ResponseSpeech => uc_api::VoiceAssistantFeature::ResponseSpeech,
        };
        feature.as_ref().to_owned()
    }
}

/// The state of a voice assistant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum VoiceAssistantState {
    /// Ready for voice commands.
    On,
    /// The device is there, but takes no voice commands at the moment.
    Off,
    /// The assistant cannot be reached. The Remote shows it as inactive.
    Unavailable,
    /// The assistant can be reached, but its state is not known.
    Unknown,
}

/// A change of the attributes of a voice assistant. It has one attribute, its state, so a
/// [`VoiceAssistantState`] can be used wherever an update is expected.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VoiceAssistantUpdate {
    state: Option<VoiceAssistantState>,
}

impl VoiceAssistantUpdate {
    /// An update that changes nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the state.
    #[must_use]
    pub fn state(mut self, state: VoiceAssistantState) -> Self {
        self.state = Some(state);
        self
    }
}

impl From<VoiceAssistantState> for VoiceAssistantUpdate {
    fn from(state: VoiceAssistantState) -> Self {
        Self::new().state(state)
    }
}

impl sealed::Sealed for VoiceAssistant {}

/// The sample rates the Integration API defines for the audio of a voice assistant.
const SAMPLE_RATES: [u64; 7] = [8000, 11025, 16000, 22050, 24000, 44100, 48000];

impl EntityKind for VoiceAssistant {
    /// A voice assistant has no commands for a [`CommandHandler`](super::CommandHandler): a
    /// voice command starts a session of its [`VoiceHandler`](crate::voice::VoiceHandler).
    type Command = std::convert::Infallible;
    type Update = VoiceAssistantUpdate;

    /// The rules the Integration API states: 1 or 2 channels, one of its sample rates, and
    /// profile names of 1 to 50 characters.
    fn validate(_features: &[String], options: &Map<String, Value>) -> Result<(), String> {
        use uc_api::VoiceAssistantOptionField as Option;
        if let Some(audio) = options
            .get(Option::AudioCfg.as_ref())
            .and_then(Value::as_object)
        {
            rules::integer_in(audio, "channels", 1..=2).map_err(|e| format!("audio_cfg: {e}"))?;
            if let Some(rate) = audio.get("sample_rate").and_then(Value::as_u64)
                && !SAMPLE_RATES.contains(&rate)
            {
                return Err(format!(
                    "audio_cfg: the sample rate {rate} is not one of {SAMPLE_RATES:?}"
                ));
            }
        }
        rules::lengths_in_list(options, Option::Profiles.as_ref(), "name", 1..=50)
    }

    fn parse_command(
        cmd_id: &str,
        _params: Map<String, Value>,
    ) -> Result<Self::Command, CommandError> {
        Err(CommandError::unknown_command(cmd_id))
    }

    fn attributes(update: Self::Update) -> Map<String, Value> {
        let mut attributes = Map::new();
        if let Some(state) = update.state {
            let state = match state {
                VoiceAssistantState::On => "ON",
                VoiceAssistantState::Off => "OFF",
                VoiceAssistantState::Unavailable => UNAVAILABLE,
                VoiceAssistantState::Unknown => UNKNOWN,
            };
            attributes.insert(STATE.to_owned(), state.into());
        }
        attributes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::SampleFormat;

    #[test]
    fn definition() {
        let entity = VoiceAssistant::entity("va-1", "Assistant");
        assert_eq!(
            serde_json::to_value(&entity.def).unwrap(),
            json!({
                "entity_id": "va-1",
                "entity_type": "voice_assistant",
                "name": { "en": "Assistant" },
                "features": []
            })
        );

        let entity = VoiceAssistant::entity("va-1", "Assistant")
            .with_features([
                VoiceAssistantFeature::Transcription,
                VoiceAssistantFeature::ResponseText,
                VoiceAssistantFeature::ResponseSpeech,
            ])
            .with_audio(AudioConfig::new(2, 8000, SampleFormat::U8))
            .with_profiles([
                VoiceProfile::new("en", "English"),
                VoiceProfile::new("de", "Deutsch")
                    .language("de")
                    .features([VoiceAssistantFeature::Transcription]),
            ])
            .with_preferred_profile("en")
            .with_attributes(VoiceAssistantState::On);
        let def = serde_json::to_value(&entity.def).unwrap();
        assert_eq!(
            def["features"],
            json!(["transcription", "response_text", "response_speech"])
        );
        assert_eq!(
            def["options"],
            json!({
                "audio_cfg": { "channels": 2, "sample_rate": 8000, "sample_format": "U8" },
                "profiles": [
                    { "id": "en", "name": "English" },
                    { "id": "de", "name": "Deutsch", "language": "de", "features": ["transcription"] }
                ],
                "preferred_profile": "en"
            })
        );
        assert_eq!(Value::Object(entity.attributes), json!({ "state": "ON" }));
    }

    #[test]
    fn audio_and_profiles_are_checked() {
        let checked = |entity: Entity<VoiceAssistant>| {
            VoiceAssistant::validate(&entity.def.features, &entity.def.options)
        };
        let audio = |channels, rate| {
            VoiceAssistant::entity("va-1", "A").with_audio(AudioConfig::new(
                channels,
                rate,
                crate::voice::SampleFormat::I16,
            ))
        };
        assert_eq!(checked(audio(2, 48000)), Ok(()));
        assert!(checked(audio(3, 16000)).unwrap_err().contains("channels"));
        assert!(checked(audio(0, 16000)).unwrap_err().contains("channels"));
        assert!(checked(audio(1, 12345)).unwrap_err().contains("12345"));

        let profile = |name: &str| {
            VoiceAssistant::entity("va-1", "A").with_profiles([VoiceProfile::new("p", name)])
        };
        assert_eq!(checked(profile(&"n".repeat(50))), Ok(()));
        assert!(checked(profile("")).is_err());
        assert!(checked(profile(&"n".repeat(51))).is_err());
    }

    #[test]
    fn updates_and_commands() {
        let attributes =
            |update: VoiceAssistantUpdate| Value::Object(VoiceAssistant::attributes(update));
        assert_eq!(attributes(VoiceAssistantUpdate::new()), json!({}));
        assert_eq!(
            attributes(VoiceAssistantState::Off.into()),
            json!({ "state": "OFF" })
        );
        assert_eq!(
            attributes(VoiceAssistantState::Unavailable.into()),
            json!({ "state": "UNAVAILABLE" })
        );
        assert_eq!(
            attributes(VoiceAssistantState::Unknown.into()),
            json!({ "state": "UNKNOWN" })
        );
        assert!(VoiceAssistant::parse_command("voice_start", Map::new()).is_err());
    }
}
