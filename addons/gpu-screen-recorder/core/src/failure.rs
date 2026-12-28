//! Failures the interface tells apart. The message stays the sentence that the overlay shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureKind {
    /// Another capture, installation or change is still in progress.
    Busy,
    /// The recorder is missing or cannot be controlled.
    Recorder,
    /// The graphics driver confirmed no usable codec.
    Encoder,
    /// The chosen codec is not available on this graphics card.
    Codec,
    /// The desktop offers no screen selection.
    Portal,
    /// The game is not playing any sound that can be identified.
    GameAudio,
    NoiseReduction,
    /// The screen selection was not answered in time.
    Timeout,
    Canceled,
    InvalidName,
    NameTaken,
    /// The chosen folder cannot receive recordings.
    Folder,
    Other,
}

#[derive(Clone, Debug)]
pub struct Failure {
    pub kind: FailureKind,
    pub message: String,
}

impl Failure {
    pub fn new(kind: FailureKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}
impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::new(FailureKind::Other, message)
    }
}
impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}
impl From<Failure> for String {
    fn from(failure: Failure) -> Self {
        failure.message
    }
}
