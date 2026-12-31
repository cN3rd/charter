#![expect(
    clippy::pub_use,
    reason = "the crate re-exports its modules as a flat session API"
)]
//! Plain data shared by the editor's model, view and native host.

mod action;
mod direction;
mod edit;
mod files;
mod host;
mod playback;
mod session;
/// Persisted user settings and their serialization.
pub mod settings;
#[cfg(test)]
mod test_support;

pub use action::{Action, Note};
pub use charter_editor::{
    playback::LoopRegion,
    timing_search::{TimingAssets, Tracker},
};
pub use direction::Direction;
pub use edit::Edit;
pub use files::{
    Discard, Files, FormatId, Leaving, Offer, Prompt, Restoring, TagTarget, UNKNOWN_ARTIST,
    UNTITLED,
};
pub use host::{Answer, AudioJob, InstallJob, Request, Ticket, TimingJob};
pub use playback::{EmbeddedArtwork, Playback, Sounds};
pub use session::recent::{RecentLook, RecentSong};
pub use session::{Clipboard, Clipped, Opened, Outcome, Question, RecoveryPlan, Session};
pub use settings::{
    AlternateRate, AutosaveSeconds, BoundedU32, InterfaceScale, LaneWidth, LatencyMs, Settings,
    SnapshotMinutes, SnapshotsKept, SnippetMs, Sound, ZoomPercent,
};

/// How a save requested by the editor went.
#[derive(Debug, PartialEq, Eq)]
pub enum Saved {
    /// Song and required audio are at this path.
    To(std::path::PathBuf),
    /// The user chose no file.
    Cancelled,
    /// Writing failed for this reason.
    Failed(String),
}

/// What the host offers to help install `FFmpeg`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FfmpegHelp {
    /// Instructions shown to the user.
    pub text: String,
    /// What the host can do.
    pub offer: FfmpegOffer,
}

impl Default for FfmpegHelp {
    fn default() -> Self {
        Self {
            text: "Install ffmpeg and set its path in Settings > Sounds.".to_owned(),
            offer: FfmpegOffer::Nothing,
        }
    }
}

/// Installation assistance available on this platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FfmpegOffer {
    /// Download a release through [`Request::InstallFfmpeg`].
    Download,
    /// Show this command for the user to copy.
    Command(String),
    /// No installation action is available.
    Nothing,
}

/// What the host offers to help install an external timing tracker executable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackerHelp {
    /// Instructions shown to the user.
    pub text: String,
    /// Whether a prebuilt release can be downloaded through [`Request::InstallTracker`].
    pub downloadable: bool,
}

impl Default for TrackerHelp {
    fn default() -> Self {
        Self {
            text: "Install the timing tracker executable and set its path in Settings > Sounds."
                .to_owned(),
            downloadable: false,
        }
    }
}

/// An artwork file and its downscaled RGBA preview, independent of the renderer.
pub type Picture = (Vec<u8>, Preview);

/// Pixels the native host decoded for an artwork preview.
#[derive(Clone, Debug)]
pub struct Preview {
    /// Width and height in pixels.
    pub size: [usize; 2],
    /// Four unmultiplied colour channels per pixel.
    pub rgba: Vec<u8>,
}

/// Deterministic property tests with no regression files.
#[cfg(test)]
fn proptest_config() -> proptest::test_runner::Config {
    proptest::test_runner::Config {
        cases: 64,
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0),
        ..proptest::test_runner::Config::default()
    }
}
