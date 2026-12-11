//! Editing a song without drawing it: which chart is open, where the cursor is and how it moves,
//! notes placed, stretched and removed under the song's ruleset plugin, the selection, undo and
//! redo, and whether there are unsaved changes.

pub mod artwork;
/// Shared fixture for tests of editing rules; the example itself belongs to its plugin.
#[cfg(test)]
pub(crate) mod demo {
    pub(crate) use charter_stepmania::demo::song;
}
mod edit;
pub mod editing;
pub mod exchange;
pub mod file_flow;
mod open_song;
pub mod playback;
mod points;
pub mod recovery;
mod song;
mod sync;
pub mod timing_search;

#[expect(
    clippy::pub_use,
    clippy::useless_attribute,
    reason = "per-song file state and recovery deadlines are part of charter-editor's API"
)]
pub use open_song::{Deadline, DeadlineAction, NO_AUDIO, OpenSong};
#[expect(
    clippy::pub_use,
    clippy::useless_attribute,
    reason = "editor song state and edits form charter-editor's flat API"
)]
pub use song::{
    ChartIndex, HistoryMark, KeepNotes, LayerIndex, LayerNotes, LayerRow, NoteAt, ReadOnly,
    Refusal, SNAPS, Selecting, Song, Step, TimedSpan, Toggled,
};
#[expect(
    clippy::pub_use,
    clippy::useless_attribute,
    reason = "timing pins are part of charter-editor's flat API"
)]
pub use sync::{Pin, Scale};

/// Deterministic property tests with no regression files.
#[cfg(test)]
fn proptest_config() -> proptest::test_runner::Config {
    proptest::test_runner::Config {
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0),
        ..proptest::test_runner::Config::default()
    }
}
