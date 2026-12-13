//! A voice session as the driver sees it, and the task that runs its handler.

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use futures_util::FutureExt;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{error, warn};

use super::{AudioConfig, VoiceError};
use crate::engine::Command;
use crate::engine::core::{Input, VoiceStartInfo};

/// How many audio chunks may wait for a handler.
pub(crate) const AUDIO_QUEUE: usize = 64;
/// How long a handler has to return after its session was aborted.
const ABORT_GRACE: Duration = Duration::from_secs(5);

/// Handles the voice commands of a voice assistant entity.
///
/// The library calls [`session`](Self::session) once per voice command, on a task of its own,
/// when the user holds the voice button of a Remote. The session ends when the function
/// returns: with `Ok` the Remote is told that the command is finished, with an error it shows
/// the error.
///
/// A function is a handler:
///
/// ```
/// use ucr_integration::voice::{VoiceError, VoiceSession};
///
/// async fn session(mut session: VoiceSession) -> Result<(), VoiceError> {
///     // Connect to the assistant here, for the audio format of `session.audio()`, and fail
///     // with `VoiceError::service_unavailable` if it cannot be reached.
///
///     // The audio, as it is spoken. The first call tells the Remote to start sending.
///     let mut bytes = 0;
///     while let Some(chunk) = session.next_chunk().await? {
///         bytes += chunk.len(); // Pass the chunk on to the assistant.
///     }
///
///     // What the assistant understood and did.
///     session.transcript("turn on the light").await?;
///     session.text_response(true, format!("Done, after {bytes} bytes of audio.")).await
/// }
/// # fn is_handler(_: impl ucr_integration::voice::VoiceHandler) {}
/// # is_handler(session);
/// ```
///
/// A session has a time limit, which the Remote sends with the command (30 seconds if it does
/// not). A handler that runs longer is dropped and the Remote shows a timeout. When the Remote
/// disconnects, the calls of the [`VoiceSession`] fail as
/// [aborted](super::VoiceErrorKind::Aborted); a handler that has not returned 5 seconds later
/// is dropped.
///
/// The Remote starts to record only after the driver is ready, and a release of the voice
/// button before that does not reach the driver. A handler that must not start the assistant
/// for a command without audio, because a session without audio shows an error on the device,
/// first waits for the first chunk of [`next_chunk`](VoiceSession::next_chunk) and starts the
/// assistant only when there is one.
///
/// Do not block the thread in a handler.
///
/// A panic in a handler is caught: the Remote gets an error event. This needs unwinding: built with `panic = "abort"`, the driver ends instead.
pub trait VoiceHandler: Send + Sync + 'static {
    /// Handles one voice command from its start to its result.
    fn session(&self, session: VoiceSession)
    -> impl Future<Output = Result<(), VoiceError>> + Send;
}

impl<F, Fut> VoiceHandler for F
where
    F: Fn(VoiceSession) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<(), VoiceError>> + Send,
{
    fn session(
        &self,
        session: VoiceSession,
    ) -> impl Future<Output = Result<(), VoiceError>> + Send {
        self(session)
    }
}

/// What the Remote sends of the audio of a session.
#[derive(Debug)]
pub(crate) enum AudioItem {
    Chunk(Bytes),
    /// No more audio follows.
    End,
}

/// What a handler reports about a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum VoiceReport {
    Ready,
    Transcript(String),
    Text { success: bool, text: String },
    Speech { url: String, mime_type: String },
}

/// A voice command in progress, as its [`VoiceHandler`] sees it.
#[derive(Debug)]
pub struct VoiceSession {
    /// The id of the session in the library.
    session: u64,
    info: VoiceStartInfo,
    engine: mpsc::Sender<Command>,
    audio: mpsc::Receiver<AudioItem>,
    aborted: CancellationToken,
    ready: bool,
    ended: bool,
}

impl VoiceSession {
    /// The id of the voice assistant entity the command is for.
    pub fn entity_id(&self) -> &str {
        &self.info.entity_id
    }

    /// The id the Remote gave the session.
    pub fn session_id(&self) -> u32 {
        self.info.session_id
    }

    /// The format of the audio the Remote sends.
    pub fn audio(&self) -> AudioConfig {
        self.info.audio
    }

    /// The id of the profile the user chose, if the entity has profiles.
    pub fn profile_id(&self) -> Option<&str> {
        self.info.profile_id.as_deref()
    }

    /// Whether the Remote wants a spoken answer, see
    /// [`speech_response`](Self::speech_response).
    pub fn wants_speech_response(&self) -> bool {
        self.info.speech_response
    }

    /// Waits until the session is aborted: because the Remote disconnected, started a new
    /// session, or the audio was not what was announced.
    ///
    /// The requests for audio fail when the session is aborted. This is for a handler that
    /// waits on something else, such as the answer of an assistant, and should end that at
    /// once. A connection to a device that needs a clean end must be closed before the handler
    /// returns:
    ///
    /// ```
    /// # use ucr_integration::voice::{VoiceError, VoiceSession};
    /// # async fn ask_assistant() -> Result<String, VoiceError> { Ok(String::new()) }
    /// # async fn handler(mut session: VoiceSession) -> Result<(), VoiceError> {
    /// let answer = tokio::select! {
    ///     () = session.aborted() => return Err(VoiceError::aborted()),
    ///     answer = ask_assistant() => answer?,
    /// };
    /// session.text_response(true, answer).await
    /// # }
    /// ```
    pub async fn aborted(&self) {
        self.aborted.cancelled().await;
    }

    /// Tells the Remote that the driver is ready for the audio. The Remote starts to send it
    /// after that, and shows the user that it listens.
    ///
    /// Calling it is optional: the first [`next_chunk`](Self::next_chunk) does it. Call it
    /// earlier if the driver has something to do between being ready and reading.
    ///
    /// # Errors
    ///
    /// An [aborted](super::VoiceErrorKind::Aborted) [`VoiceError`] if the session was ended.
    pub async fn ready(&mut self) -> Result<(), VoiceError> {
        if !self.ready {
            self.report(VoiceReport::Ready).await?;
            self.ready = true;
        }
        Ok(())
    }

    /// Waits for the next chunk of audio: raw samples in the format of
    /// [`audio`](Self::audio), usually 100 to 200 milliseconds of it. Returns `None` when the
    /// user has released the voice button and all audio was read.
    ///
    /// Read without delay: at most 64 chunks wait for the handler, and the session ends with an
    /// error when more arrive.
    ///
    /// # Errors
    ///
    /// An [aborted](super::VoiceErrorKind::Aborted) [`VoiceError`] if the session was ended.
    pub async fn next_chunk(&mut self) -> Result<Option<Bytes>, VoiceError> {
        self.ready().await?;
        if self.ended {
            return Ok(None);
        }
        let item = tokio::select! {
            // An ended session delivers no audio that still waits.
            biased;
            () = self.aborted.cancelled() => None,
            item = self.audio.recv() => item,
        };
        match item {
            Some(AudioItem::Chunk(chunk)) => Ok(Some(chunk)),
            Some(AudioItem::End) => {
                self.ended = true;
                Ok(None)
            }
            None => Err(VoiceError::aborted()),
        }
    }

    /// Reports the words the assistant understood. The Remote shows them.
    ///
    /// # Errors
    ///
    /// An [aborted](super::VoiceErrorKind::Aborted) [`VoiceError`] if the session was ended.
    pub async fn transcript(&mut self, text: impl Into<String>) -> Result<(), VoiceError> {
        self.report(VoiceReport::Transcript(text.into())).await
    }

    /// Reports what the assistant did, as a text for the user, and whether it succeeded.
    ///
    /// # Errors
    ///
    /// An [aborted](super::VoiceErrorKind::Aborted) [`VoiceError`] if the session was ended.
    pub async fn text_response(
        &mut self,
        success: bool,
        text: impl Into<String>,
    ) -> Result<(), VoiceError> {
        let text = text.into();
        self.report(VoiceReport::Text { success, text }).await
    }

    /// Reports a spoken answer: the address of an audio file the Remote can fetch and play,
    /// and its MIME type, for example `audio/mpeg`.
    ///
    /// # Errors
    ///
    /// An [aborted](super::VoiceErrorKind::Aborted) [`VoiceError`] if the session was ended.
    pub async fn speech_response(
        &mut self,
        url: impl Into<String>,
        mime_type: impl Into<String>,
    ) -> Result<(), VoiceError> {
        let (url, mime_type) = (url.into(), mime_type.into());
        self.report(VoiceReport::Speech { url, mime_type }).await
    }

    async fn report(&mut self, report: VoiceReport) -> Result<(), VoiceError> {
        if self.aborted.is_cancelled() {
            return Err(VoiceError::aborted());
        }
        let session = self.session;
        let event = Command::Input(Input::VoiceEvent { session, report });
        self.engine
            .send(event)
            .await
            .map_err(|_| VoiceError::aborted())
    }
}

type SessionCall = Pin<Box<dyn Future<Output = Result<(), VoiceError>> + Send>>;
/// A [`VoiceHandler`] of any type.
pub(crate) type ErasedVoiceHandler = Arc<dyn Fn(VoiceSession) -> SessionCall + Send + Sync>;

pub(crate) fn erase(handler: impl VoiceHandler) -> ErasedVoiceHandler {
    let handler = Arc::new(handler);
    Arc::new(move |session| {
        let handler = handler.clone();
        Box::pin(async move { handler.session(session).await })
    })
}

/// The engine's side of a running session.
pub(crate) struct VoiceLink {
    /// The audio for the handler.
    pub(crate) audio: mpsc::Sender<AudioItem>,
    /// Cancelled when the session is ended from outside.
    pub(crate) aborted: CancellationToken,
}

/// Starts the task that runs a handler for a session and reports its result to the engine.
pub(crate) fn spawn(
    handler: &ErasedVoiceHandler,
    session: u64,
    info: VoiceStartInfo,
    engine: mpsc::Sender<Command>,
) -> VoiceLink {
    let (audio, audio_rx) = mpsc::channel(AUDIO_QUEUE);
    let aborted = CancellationToken::new();
    let timeout = info.timeout;
    let voice_session = VoiceSession {
        session,
        info,
        engine: engine.clone(),
        audio: audio_rx,
        aborted: aborted.clone(),
        ready: false,
        ended: false,
    };
    let call = handler(voice_session);
    tokio::spawn(run(call, session, timeout, engine, aborted.clone()));
    VoiceLink { audio, aborted }
}

async fn run(
    call: SessionCall,
    session: u64,
    timeout: Duration,
    engine: mpsc::Sender<Command>,
    aborted: CancellationToken,
) {
    // The handler is driver code: a panic must not go unanswered. Unwind safety: nothing of
    // the handler is used after a panic.
    let call = AssertUnwindSafe(call).catch_unwind();
    let grace = async {
        aborted.cancelled().await;
        tokio::time::sleep(ABORT_GRACE).await;
    };
    let result = tokio::select! {
        result = call => match result {
            Ok(result) => result,
            Err(_) => {
                error!(session, "the voice handler panicked");
                Err(VoiceError::unexpected("the voice handler failed unexpectedly"))
            }
        },
        () = tokio::time::sleep(timeout) => {
            warn!(session, "the voice handler did not finish in time");
            Err(VoiceError::timeout("the voice command took too long"))
        }
        () = grace => Err(VoiceError::aborted()),
    };
    // An error means the engine has stopped.
    let finished = Input::VoiceFinished { session, result };
    let _ = engine.send(Command::Input(finished)).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::{SampleFormat, VoiceErrorKind};

    const TIMEOUT: Duration = Duration::from_secs(30);

    /// A handler that reads the audio and then does what the last chunk says.
    async fn handler(mut session: VoiceSession) -> Result<(), VoiceError> {
        assert_eq!(session.entity_id(), "va-1");
        assert_eq!(session.session_id(), 8);
        assert_eq!(
            session.audio(),
            AudioConfig::new(1, 8000, SampleFormat::I16)
        );
        assert_eq!(session.profile_id(), Some("de"));
        assert!(session.wants_speech_response());

        let mut audio = Vec::new();
        while let Some(chunk) = session.next_chunk().await? {
            audio.extend_from_slice(&chunk);
        }
        // The end of the audio stays the end.
        assert_eq!(session.next_chunk().await?, None);
        match audio.last() {
            Some(1) => return Err(VoiceError::no_text_recognized("silence")),
            Some(2) => panic!("the handler panics"),
            Some(3) => std::future::pending::<()>().await,
            Some(4) => {
                // Waits for an assistant that does not answer, until the session is aborted.
                tokio::select! {
                    () = session.aborted() => return Err(VoiceError::unexpected("aborted")),
                    () = std::future::pending::<()>() => {}
                }
            }
            _ => {}
        }
        session.transcript(format!("{} bytes", audio.len())).await?;
        session.text_response(true, "done").await?;
        session
            .speech_response("http://host/a.mp3", "audio/mpeg")
            .await
    }

    struct Fixture {
        link: VoiceLink,
        engine: mpsc::Receiver<Command>,
    }

    impl Fixture {
        fn start() -> Self {
            let (engine_tx, engine) = mpsc::channel(8);
            let info = VoiceStartInfo {
                entity_id: "va-1".to_owned(),
                session_id: 8,
                audio: AudioConfig::new(1, 8000, SampleFormat::I16),
                profile_id: Some("de".to_owned()),
                speech_response: true,
                timeout: TIMEOUT,
            };
            let link = spawn(&erase(handler), 5, info, engine_tx);
            Self { link, engine }
        }

        async fn input(&mut self) -> Input {
            match self.engine.recv().await {
                Some(Command::Input(input)) => input,
                _ => panic!("the session sends an input"),
            }
        }

        async fn report(&mut self) -> VoiceReport {
            match self.input().await {
                Input::VoiceEvent { session: 5, report } => report,
                other => panic!("not a report: {other:?}"),
            }
        }

        async fn result(&mut self) -> Result<(), VoiceError> {
            match self.input().await {
                Input::VoiceFinished { session: 5, result } => result,
                other => panic!("not a result: {other:?}"),
            }
        }

        async fn speak(&mut self, chunks: &[&'static [u8]]) {
            assert_eq!(self.report().await, VoiceReport::Ready);
            for chunk in chunks {
                let chunk = AudioItem::Chunk(Bytes::from_static(chunk));
                self.link.audio.send(chunk).await.unwrap();
            }
            self.link.audio.send(AudioItem::End).await.unwrap();
        }
    }

    #[tokio::test]
    async fn a_session_from_ready_to_finished() {
        let mut session = Fixture::start();
        // `ready` is reported once, by the first request for audio.
        session.speak(&[&[9, 9], &[9]]).await;

        assert_eq!(
            session.report().await,
            VoiceReport::Transcript("3 bytes".into())
        );
        assert_eq!(
            session.report().await,
            VoiceReport::Text {
                success: true,
                text: "done".into()
            }
        );
        assert_eq!(
            session.report().await,
            VoiceReport::Speech {
                url: "http://host/a.mp3".into(),
                mime_type: "audio/mpeg".into()
            }
        );
        assert_eq!(session.result().await, Ok(()));
    }

    #[tokio::test]
    async fn an_error_and_a_panic_of_the_handler_are_reported() {
        let mut session = Fixture::start();
        session.speak(&[&[1]]).await;
        assert_eq!(
            session.result().await,
            Err(VoiceError::no_text_recognized("silence"))
        );

        let mut session = Fixture::start();
        session.speak(&[&[2]]).await;
        let error = session.result().await.unwrap_err();
        assert_eq!(error.kind(), VoiceErrorKind::Unexpected);
    }

    #[tokio::test(start_paused = true)]
    async fn a_handler_that_hangs_times_out() {
        let mut session = Fixture::start();
        let started = tokio::time::Instant::now();
        session.speak(&[&[3]]).await;
        let error = session.result().await.unwrap_err();
        assert_eq!(error.kind(), VoiceErrorKind::Timeout);
        assert_eq!(started.elapsed(), TIMEOUT);
    }

    #[tokio::test]
    async fn a_handler_learns_that_the_session_was_aborted() {
        let mut session = Fixture::start();
        session.speak(&[&[4]]).await;
        // Until the handler has read the audio and waits for its assistant.
        tokio::time::sleep(Duration::from_millis(50)).await;
        session.link.aborted.cancel();
        assert_eq!(
            session.result().await,
            Err(VoiceError::unexpected("aborted"))
        );
    }

    #[tokio::test]
    async fn an_aborted_session_fails_the_request_for_audio() {
        let mut session = Fixture::start();
        assert_eq!(session.report().await, VoiceReport::Ready);
        // Audio that waits is not delivered anymore.
        let chunk = AudioItem::Chunk(Bytes::from_static(&[9]));
        session.link.audio.send(chunk).await.unwrap();
        session.link.aborted.cancel();

        assert_eq!(session.result().await, Err(VoiceError::aborted()));
    }
}
