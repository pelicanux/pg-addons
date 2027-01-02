//! What can go wrong, without words: the interface explains each case in the person's language.
use std::io;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// ANR has to be downloaded first.
    MissingAnr,
    /// The game has a version of ANR that only generates frames.
    OlderAnr,
    /// nr-record has to be downloaded first.
    MissingRecorder,
    /// The downloaded nr-record has no comparison program.
    MissingViewer,
    /// The game has no OptiScaler to work with.
    MissingOptiScaler,
    NotInstalled,
    LinuxGame,
    UnknownFolder,
    GameRunning,
    /// Another operation of this integration is still running.
    Busy,
    /// The option does not accept the value.
    Value,
    /// The project publishes no usable package.
    NoRelease,
    Network(String),
    /// The downloaded package is not what this integration knows how to use.
    Package(String),
    Files(String),
}

pub type Result<T> = std::result::Result<T, Failure>;

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Files(error.to_string())
    }
}

/// The shared libraries report file problems as text.
impl From<String> for Failure {
    fn from(error: String) -> Self {
        Self::Files(error)
    }
}
