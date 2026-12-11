//! Pending file operations and answers independent of their dialogs.

use std::path::PathBuf;

use charter_editor::Song;
use charter_editor::exchange::{Choosing, Exporting};

/// Title of a new song without one typed or found in audio tags.
pub const UNTITLED: &str = "Untitled";
/// Artist of a new song without one typed or found in audio tags.
pub const UNKNOWN_ARTIST: &str = "Unknown artist";
use charter_editor::file_flow::FileFlow;

/// Position of a format offered for an import or export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormatId(pub usize);

/// Question the session is waiting for the view to present.
#[derive(Debug)]
pub enum Prompt {
    /// Create a song using the view's editable draft.
    NewSong,
    /// Decide what to do with edits before replacing or closing the song.
    SaveChanges,
    /// Restore changes found in an autosave.
    Restore,
    /// Accept tags from an audio file.
    OfferTags,
    /// Select the plugin format that reads or writes the chosen file.
    ChooseFormat {
        /// Names to show, in the same order as their [`FormatId`]s.
        options: Vec<String>,
        /// Whether this choice is importing rather than exporting.
        importing: bool,
    },
}

/// Where accepted tags from an audio file belong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagTarget {
    /// The new-song draft.
    Draft,
    /// The open song.
    Song,
}

/// Tags read from an audio file, pending a decision.
#[derive(Debug)]
pub struct Offer {
    /// Where accepted tags belong.
    pub target: TagTarget,
    /// Title from the audio tags, if it would change the song's title.
    pub title: Option<String>,
    /// Artist from the audio tags, if it would change the song's artist.
    pub artist: Option<String>,
}

/// What would lose the open song's unsaved changes.
#[derive(Debug)]
pub enum Discard {
    /// Closing the window.
    Close,
    /// Opening another song, read from `path` unless it is the demo.
    Open {
        /// The opened song's file, or none for the demo.
        path: Option<PathBuf>,
        /// The replacement song, held until the current song can be discarded.
        song: Box<Song>,
        /// Whether the song is the autosave, restored.
        restored: bool,
        /// The audio file dropped on the song, when an autosave kept it.
        audio: Option<PathBuf>,
        /// Artwork bytes kept by the autosave until this song opens.
        artwork: Option<Vec<u8>>,
        /// What to tell the user once it is open.
        note: Option<String>,
    },
}

/// Unsaved changes from an earlier run, pending a restore decision.
#[derive(Debug)]
pub struct Restoring {
    /// File the autosaved song belongs to, if one was chosen.
    pub path: Option<PathBuf>,
    /// Audio file dropped onto the autosaved song, if any.
    pub audio: Option<PathBuf>,
    /// The autosaved song to offer for restoration.
    pub song: Box<Song>,
    /// Artwork bytes not yet saved beside the song, if any.
    pub artwork: Option<Vec<u8>>,
}

/// How far the session is in closing, once the user chose to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Leaving {
    /// No close request is under way.
    #[default]
    Staying,
    /// The host's window is to be told to close.
    Now,
    /// Closing, whatever changes are left: a close request goes through.
    Going,
}

/// File flow and decisions waiting on the host or user.
#[derive(Debug, Default)]
pub struct Files {
    /// Work held up by the open song's unsaved changes.
    pub pending: FileFlow<Discard>,
    /// Closing progress.
    pub leaving: Leaving,
    /// An autosaved song awaiting a restore decision.
    pub restoring: Option<Restoring>,
    /// Audio tags awaiting an import decision.
    pub offer: Option<Offer>,
    /// Platform data folder displayed on the settings page.
    pub data_folder: Option<PathBuf>,
    /// Audio selected in the new-song draft, for matching embedded-cover answers.
    pub draft_audio: Option<PathBuf>,
    /// Format choices waiting for a user's selection.
    pub choosing: Option<Choosing>,
    /// Export waiting for the host to finish writing all its files.
    pub exporting: Option<Exporting>,
    /// Whether the new-song form should be shown.
    pub new_song: bool,
    /// Tags read for the current draft audio, pending a comparison with its edited text.
    pub draft_tags: Option<(PathBuf, Offer)>,
    /// Accepted draft tags waiting for the view to fill its editable fields.
    pub prefill: Option<Offer>,
}

impl Files {
    /// The most immediate question the session needs the view to ask.
    #[must_use]
    pub fn prompt(&self) -> Option<Prompt> {
        if self.restoring.is_some() {
            Some(Prompt::Restore)
        } else if self.pending.is_asking() {
            Some(Prompt::SaveChanges)
        } else if self.offer.is_some() {
            Some(Prompt::OfferTags)
        } else if let Some(choosing) = &self.choosing {
            Some(Prompt::ChooseFormat {
                options: choosing
                    .formats
                    .iter()
                    .map(|(_, _, name)| name.clone())
                    .collect(),
                importing: matches!(
                    choosing.file,
                    charter_editor::exchange::Pending::Import { .. }
                ),
            })
        } else if self.new_song {
            Some(Prompt::NewSong)
        } else {
            None
        }
    }
}
