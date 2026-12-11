//! Playback and artwork state independent of the view.

use std::path::PathBuf;

use charter_audio::playback::{AudioStatus, PlayedAudio};

use crate::{Picture, Settings};

/// Playback state with audio-typed and settings-typed results.
pub type Playback = charter_editor::playback::Playback<AudioStatus, PlayedAudio, Sounds>;

/// Cover artwork embedded in an audio file, pending a song opening.
#[derive(Debug)]
pub struct EmbeddedArtwork {
    /// Audio file that held this picture.
    pub file: PathBuf,
    /// Picture file extension to use when saving.
    pub extension: String,
    /// Decoded picture.
    pub picture: Picture,
}

/// The settings playback is mixed and stretched with: a change to any of them plays again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent settings compared as a whole"
)]
pub struct Sounds {
    /// Whether changing playback speed preserves audio pitch.
    keep_pitch: bool,
    /// Whether note heads make a sound as playback passes them.
    note_ticks: bool,
    /// Which sound note heads play when note ticks are on.
    tick_sound: crate::Sound,
    /// Whether note ticks are pitched by their lane.
    tuned_lanes: bool,
    /// Whether the playback includes beat clicks.
    metronome: bool,
    /// Which set of sounds supplies accented and unaccented clicks.
    metronome_sound: charter_audio::Kit,
    /// Whether clicks play on the timing grid rather than just on beats.
    metronome_grid: bool,
}

impl Sounds {
    /// The playback settings that require a replay when changed.
    #[must_use]
    pub const fn of(settings: &Settings) -> Self {
        Self {
            keep_pitch: settings.keep_pitch,
            note_ticks: settings.note_ticks,
            tick_sound: settings.tick_sound,
            tuned_lanes: settings.tuned_lanes,
            metronome: settings.metronome,
            metronome_sound: settings.metronome_sound,
            metronome_grid: settings.metronome_grid,
        }
    }
}
