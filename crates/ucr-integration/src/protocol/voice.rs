//! The voice messages on the wire: the parameters of `voice_start`, and the binary frames.

use bytes::Bytes;
use prost::Message;
use serde::Deserialize;
use uc_api::intg::proto::integration_message::Message as ProtoMessage;
use uc_api::intg::proto::{
    AudioFormat as ProtoCodec, IntegrationMessage, SampleFormat as ProtoFormat,
};

use crate::voice::{AudioConfig, SampleFormat};

/// The parameters of the `voice_start` command. `uc_api` has a type for the audio format, but
/// it rejects the sample formats `I8` and `U8`.
#[derive(Debug, Deserialize)]
pub(crate) struct VoiceStart {
    pub(crate) session_id: u32,
    #[serde(default)]
    audio_cfg: Option<AudioCfg>,
    #[serde(default)]
    pub(crate) speech_response: Option<bool>,
    /// In seconds.
    #[serde(default)]
    pub(crate) timeout: Option<u64>,
    #[serde(default)]
    pub(crate) profile_id: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct AudioCfg {
    channels: Option<u8>,
    sample_rate: Option<u32>,
    sample_format: Option<String>,
}

impl VoiceStart {
    /// The audio format of the session: what the command names, and the defaults for the
    /// rest. `None` if it names a sample format that does not exist.
    pub(crate) fn audio(&self) -> Option<AudioConfig> {
        let default = AudioConfig::default();
        let Some(cfg) = &self.audio_cfg else {
            return Some(default);
        };
        let sample_format = match &cfg.sample_format {
            Some(name) => SampleFormat::named(name)?,
            None => default.sample_format,
        };
        Some(AudioConfig::new(
            // 0 channels cannot be meant: the default.
            cfg.channels
                .filter(|&channels| channels != 0)
                .unwrap_or(default.channels),
            cfg.sample_rate.unwrap_or(default.sample_rate),
            sample_format,
        ))
    }
}

/// A binary frame of a Remote.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum VoiceFrame {
    /// Audio follows.
    Begin { session_id: u32, audio: Announced },
    /// Audio samples.
    Data { session_id: u32, samples: Bytes },
    /// No more audio follows.
    End { session_id: u32 },
}

/// The audio format a Remote announces before it sends audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Announced {
    /// None: the format of `voice_start` applies.
    Nothing,
    Format(AudioConfig),
    /// A format the library does not know.
    Unknown,
}

/// A binary frame that is not a message of the Integration API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NotProtobuf;

/// Reads a binary frame. The samples are not copied. `Ok(None)` for a message this version
/// does not know, which a newer Remote may send.
pub(crate) fn decode(frame: Bytes) -> Result<Option<VoiceFrame>, NotProtobuf> {
    let message = IntegrationMessage::decode(frame).map_err(|_| NotProtobuf)?;
    let Some(message) = message.message else {
        return Ok(None);
    };
    let frame = match message {
        ProtoMessage::VoiceBegin(begin) => {
            let audio = match begin.configuration {
                None => Announced::Nothing,
                Some(cfg) => {
                    let format = match ProtoFormat::try_from(cfg.sample_format) {
                        Ok(ProtoFormat::I8) => Some(SampleFormat::I8),
                        Ok(ProtoFormat::I16) => Some(SampleFormat::I16),
                        Ok(ProtoFormat::I32) => Some(SampleFormat::I32),
                        Ok(ProtoFormat::U8) => Some(SampleFormat::U8),
                        Ok(ProtoFormat::U16) => Some(SampleFormat::U16),
                        Ok(ProtoFormat::U32) => Some(SampleFormat::U32),
                        Ok(ProtoFormat::F32) => Some(SampleFormat::F32),
                        Ok(ProtoFormat::Unknown) | Err(_) => None,
                    };
                    // "Optional. Default: 1": an unset proto3 field arrives as 0.
                    let channels = if cfg.channels == 0 { 1 } else { cfg.channels };
                    // "Optional. Default: PCM": unset arrives as `Unknown`. Another codec is
                    // not raw samples, so it must not reach the handler as such.
                    let pcm = matches!(
                        ProtoCodec::try_from(cfg.format),
                        Ok(ProtoCodec::Unknown | ProtoCodec::Pcm)
                    );
                    match (u8::try_from(channels), format) {
                        (Ok(channels), Some(format)) if pcm => {
                            Announced::Format(AudioConfig::new(channels, cfg.sample_rate, format))
                        }
                        _ => Announced::Unknown,
                    }
                }
            };
            Some(VoiceFrame::Begin {
                session_id: begin.session_id,
                audio,
            })
        }
        ProtoMessage::VoiceData(data) => Some(VoiceFrame::Data {
            session_id: data.session_id,
            samples: data.samples,
        }),
        ProtoMessage::VoiceEnd(end) => Some(VoiceFrame::End {
            session_id: end.session_id,
        }),
    };
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::protocol::entity::data;

    #[test]
    fn voice_start_parameters() {
        let start: VoiceStart = data(Some(&json!({ "session_id": 8 }))).unwrap();
        assert_eq!(start.session_id, 8);
        assert_eq!(start.audio(), Some(AudioConfig::default()));
        assert_eq!(
            (start.speech_response, start.timeout, &start.profile_id),
            (None, None, &None)
        );

        let start: VoiceStart = data(Some(&json!({
            "session_id": 9,
            "audio_cfg": { "channels": 2, "sample_rate": 8000, "sample_format": "U8" },
            "speech_response": true,
            "timeout": 20,
            "profile_id": "de"
        })))
        .unwrap();
        assert_eq!(
            start.audio(),
            Some(AudioConfig::new(2, 8000, SampleFormat::U8))
        );
        assert_eq!(start.speech_response, Some(true));
        assert_eq!(start.timeout, Some(20));
        assert_eq!(start.profile_id.as_deref(), Some("de"));

        // What is not named has its default.
        let start: VoiceStart = data(Some(
            &json!({ "session_id": 1, "audio_cfg": { "sample_rate": 8000 } }),
        ))
        .unwrap();
        assert_eq!(
            start.audio(),
            Some(AudioConfig::new(1, 8000, SampleFormat::I16))
        );

        let start: VoiceStart = data(Some(
            &json!({ "session_id": 1, "audio_cfg": { "sample_format": "MP3" } }),
        ))
        .unwrap();
        assert_eq!(start.audio(), None);
        assert!(data::<VoiceStart>(Some(&json!({ "audio_cfg": {} }))).is_none());
        assert!(data::<VoiceStart>(None).is_none());
    }

    // Protobuf by hand: a field is a tag byte (number << 3 | wire type), then a varint or a
    // length and bytes. All numbers here are below 128, so a varint is one byte.

    #[test]
    fn binary_frames() {
        // voice_begin (field 1) { session_id: 8, configuration (field 2) { channels: 1,
        // sample_rate: 8000, sample_format: I16 (2), format: PCM (1) } }
        let begin = [
            0x0a, 0x0d, 0x08, 0x08, 0x12, 0x09, 0x08, 0x01, 0x10, 0xc0, 0x3e, 0x18, 0x02, 0x20,
            0x01,
        ];
        assert_eq!(
            decode(Bytes::copy_from_slice(&begin)),
            Ok(Some(VoiceFrame::Begin {
                session_id: 8,
                audio: Announced::Format(AudioConfig::new(1, 8000, SampleFormat::I16)),
            }))
        );
        // voice_begin { session_id: 8 }
        assert_eq!(
            decode(Bytes::from_static(&[0x0a, 0x02, 0x08, 0x08])),
            Ok(Some(VoiceFrame::Begin {
                session_id: 8,
                audio: Announced::Nothing,
            }))
        );
        // voice_begin { session_id: 8, configuration { channels: 1, sample_format: 9 } }
        assert_eq!(
            decode(Bytes::from_static(&[
                0x0a, 0x08, 0x08, 0x08, 0x12, 0x04, 0x08, 0x01, 0x18, 0x09
            ])),
            Ok(Some(VoiceFrame::Begin {
                session_id: 8,
                audio: Announced::Unknown,
            }))
        );

        // voice_data (field 2) { session_id: 8, samples: [1, 2, 3] }
        let data = Bytes::from_static(&[0x12, 0x07, 0x08, 0x08, 0x12, 0x03, 0x01, 0x02, 0x03]);
        let Ok(Some(VoiceFrame::Data {
            session_id,
            samples,
        })) = decode(data.clone())
        else {
            panic!("a data frame");
        };
        assert_eq!((session_id, &samples[..]), (8, &[1, 2, 3][..]));
        // The samples are a part of the frame, not a copy.
        assert_eq!(samples.as_ptr(), data[6..].as_ptr());

        // voice_end (field 3) { session_id: 8 }
        assert_eq!(
            decode(Bytes::from_static(&[0x1a, 0x02, 0x08, 0x08])),
            Ok(Some(VoiceFrame::End { session_id: 8 }))
        );
    }

    #[test]
    fn only_pcm_audio_is_known() {
        use uc_api::intg::proto::{AudioConfiguration, RemoteVoiceBegin};
        let begin = |format: i32| {
            let configuration = AudioConfiguration {
                channels: 1,
                sample_rate: 8000,
                sample_format: ProtoFormat::I16.into(),
                format,
            };
            let begin = RemoteVoiceBegin {
                session_id: 8,
                configuration: Some(configuration),
            };
            let message = IntegrationMessage {
                message: Some(ProtoMessage::VoiceBegin(begin)),
            };
            match decode(Bytes::from(message.encode_to_vec())) {
                Ok(Some(VoiceFrame::Begin { audio, .. })) => audio,
                other => panic!("{other:?}"),
            }
        };
        let pcm = Announced::Format(AudioConfig::new(1, 8000, SampleFormat::I16));
        // Not set, and PCM.
        assert_eq!(begin(0), pcm);
        assert_eq!(begin(ProtoCodec::Pcm.into()), pcm);
        // A codec of a newer Remote.
        assert_eq!(begin(2), Announced::Unknown);
    }

    #[test]
    fn no_channels_means_one() {
        // voice_begin { session_id: 8, configuration { sample_rate: 8000, sample_format: I16 } }
        let begin = [
            0x0a, 0x0b, 0x08, 0x08, 0x12, 0x07, 0x10, 0xc0, 0x3e, 0x18, 0x02, 0x20, 0x01,
        ];
        assert_eq!(
            decode(Bytes::copy_from_slice(&begin)),
            Ok(Some(VoiceFrame::Begin {
                session_id: 8,
                audio: Announced::Format(AudioConfig::new(1, 8000, SampleFormat::I16)),
            }))
        );
    }

    #[test]
    fn frames_that_are_not_voice_messages() {
        assert_eq!(
            decode(Bytes::from_static(b"not protobuf")),
            Err(NotProtobuf)
        );
        // No message, or one of a newer Remote: a field this version does not know.
        assert_eq!(decode(Bytes::new()), Ok(None));
        assert_eq!(decode(Bytes::from_static(&[0x78, 0x01])), Ok(None));
    }
}
