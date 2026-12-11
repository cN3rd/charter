//! File identity and recovery bookkeeping for a song being edited.

use std::path::{Path, PathBuf};

use charter_core::Error;

use crate::Song;
use crate::artwork::Pictures;

/// Audio named by a new song before a file is chosen.
pub const NO_AUDIO: &str = "no-audio-yet";

/// What to do about a recovery write at this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DeadlineAction {
    /// No write is needed.
    Idle,
    /// Request another frame after this many seconds.
    Wait(f64),
    /// Write the current revision.
    Write,
}

/// Delay between a song changing and a recovery write.
#[derive(Debug, Default)]
pub struct Deadline {
    /// Time the wait ends, in seconds on the frame clock.
    due: Option<f64>,
    /// Revision last written or opened.
    done: Option<u64>,
}

impl Deadline {
    /// Check the deadline at `now` seconds on the frame clock.
    pub fn check(&mut self, now: f64, revision: u64, after: Option<f64>) -> DeadlineAction {
        let Some(after) = after else {
            self.due = None;
            return DeadlineAction::Idle;
        };
        if self.done == Some(revision) {
            return DeadlineAction::Idle;
        }
        let due = *self.due.get_or_insert(now + after);
        if now < due {
            return DeadlineAction::Wait(due - now);
        }
        // A failed write waits afresh rather than retrying every frame.
        self.due = None;
        DeadlineAction::Write
    }

    /// Record a completed write.
    pub const fn wrote(&mut self, revision: u64) {
        self.done = Some(revision);
        self.due = None;
    }

    /// Lets a failed write be tried again once a fresh wait is up.
    pub const fn retry(&mut self) {
        self.done = None;
    }

    /// Forget the last write and its wait.
    pub const fn forget(&mut self) {
        self.done = None;
        self.due = None;
    }
}

/// A song and the file bookkeeping that follows it across edits.
#[derive(Debug)]
pub struct OpenSong {
    /// The song being edited.
    pub song: Song,
    /// The chart file, when it has been saved.
    pub path: Option<PathBuf>,
    /// An audio file dropped on the song, before it is copied beside the chart.
    pub audio_file: Option<PathBuf>,
    /// Artwork bytes, ownership and undo history of this song.
    pub artwork: Pictures,
    /// Time to next autosave.
    pub edits: Deadline,
    /// Time to next snapshot.
    pub snapshots: Deadline,
}

impl OpenSong {
    /// Start tracking a song opened at its current revision.
    #[must_use]
    pub fn new(song: Song, path: Option<PathBuf>, audio_file: Option<PathBuf>) -> Self {
        let mut snapshots = Deadline::default();
        snapshots.wrote(song.revision());
        Self {
            song,
            path,
            audio_file,
            artwork: Pictures::default(),
            edits: Deadline::default(),
            snapshots,
        }
    }

    /// Folder containing the chart file, if known.
    #[must_use]
    pub fn song_folder(&self) -> Option<PathBuf> {
        self.path.as_ref()?.parent().map(Path::to_path_buf)
    }

    /// Artwork file the song names, beside its chart, if both are known.
    #[must_use]
    pub fn artwork_file(&self) -> Option<PathBuf> {
        let name = self.song.document().document().metadata.artwork.as_ref()?;
        Some(self.song_folder()?.join(name.as_str()))
    }

    /// Audio file matching the song's current audio resource, if it is known.
    #[must_use]
    pub fn audio_file(&self) -> Option<PathBuf> {
        let audio = self.song.document().document().metadata.audio.as_str();
        if audio == NO_AUDIO {
            return None;
        }
        self.audio_file
            .as_ref()
            .filter(|file| {
                file.file_name()
                    .is_some_and(|name| name.to_str() == Some(audio))
            })
            .cloned()
            .or_else(|| Some(self.path.as_ref()?.parent()?.join(audio)))
    }

    /// The recoverable song with any artwork not yet beside it.
    ///
    /// # Errors
    ///
    /// Returns an error if serialization fails.
    pub fn autosave(&self) -> Result<Vec<u8>, Error> {
        crate::recovery::write(
            self.path.as_deref(),
            self.audio_file.as_deref(),
            self.song.document().document(),
            self.artwork
                .current
                .as_ref()
                .and_then(super::artwork::Artwork::unsaved),
        )
    }

    /// Audio source and destination when saving the chart to `path` needs a copy.
    #[must_use]
    pub fn audio_copy_for(&self, path: &Path) -> Option<(PathBuf, PathBuf)> {
        let from = self.audio_file()?;
        let to = path
            .parent()?
            .join(self.song.document().document().metadata.audio.as_str());
        (from != to).then_some((from, to))
    }

    /// Record a successful save to `path`.
    pub fn saved(&mut self, path: PathBuf) {
        self.song.mark_saved();
        self.audio_file = None;
        self.path = Some(path);
        if let Some(artwork) = &mut self.artwork.current {
            artwork.saved();
        }
        self.artwork.on_disk = self.artwork_file();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    #[test]
    fn deadline_waits_from_first_ask_and_writes_only_a_new_revision() {
        let mut deadline = Deadline::default();
        assert_eq!(
            deadline.check(10.0, 2, Some(5.0)),
            DeadlineAction::Wait(5.0)
        );
        assert_eq!(
            deadline.check(12.0, 3, Some(5.0)),
            DeadlineAction::Wait(3.0)
        );
        assert_eq!(deadline.check(15.0, 3, Some(5.0)), DeadlineAction::Write);
        deadline.wrote(3);
        assert_eq!(deadline.check(20.0, 3, Some(5.0)), DeadlineAction::Idle);
        assert_eq!(
            deadline.check(21.0, 4, Some(5.0)),
            DeadlineAction::Wait(5.0)
        );
    }

    #[test]
    fn disabled_deadline_clears_wait_and_forget_clears_written_revision() {
        let mut deadline = Deadline::default();
        assert_eq!(
            deadline.check(10.0, 1, Some(5.0)),
            DeadlineAction::Wait(5.0)
        );
        assert_eq!(deadline.check(12.0, 1, None), DeadlineAction::Idle);
        assert_eq!(
            deadline.check(13.0, 1, Some(5.0)),
            DeadlineAction::Wait(5.0)
        );
        deadline.wrote(1);
        deadline.forget();
        assert_eq!(
            deadline.check(19.0, 1, Some(5.0)),
            DeadlineAction::Wait(5.0)
        );
    }

    #[test]
    fn a_failed_write_keeps_the_wait_still_standing_and_a_write_ends_it() {
        let mut deadline = Deadline {
            due: Some(12.0),
            done: Some(7),
        };

        deadline.retry();
        assert_eq!(deadline.done, None);
        assert_eq!(
            deadline.due,
            Some(12.0),
            "the wait that led to the failed write still stands"
        );

        deadline.wrote(9);
        assert_eq!(deadline.done, Some(9));
        assert_eq!(
            deadline.due, None,
            "a write ends the wait it was waiting on"
        );

        deadline.forget();
        assert_eq!((deadline.done, deadline.due), (None, None));
    }

    #[test]
    fn failed_write_waits_afresh_before_trying_again() {
        let mut deadline = Deadline::default();
        assert_eq!(
            deadline.check(10.0, 1, Some(2.0)),
            DeadlineAction::Wait(2.0)
        );
        assert_eq!(deadline.check(12.0, 1, Some(2.0)), DeadlineAction::Write);
        deadline.retry();
        assert_eq!(
            deadline.check(13.0, 1, Some(2.0)),
            DeadlineAction::Wait(2.0)
        );
        assert_eq!(deadline.check(15.0, 1, Some(2.0)), DeadlineAction::Write);
    }

    #[test]
    fn open_song_resolves_audio_and_serializes_its_file_identity() {
        let song = Song::new(demo::song(), &[]);
        let mut open = OpenSong::new(
            song,
            Some(PathBuf::from("songs/demo.json")),
            Some(PathBuf::from("/music/demo.ogg")),
        );
        assert_eq!(open.song_folder(), Some(PathBuf::from("songs")));
        assert_eq!(open.audio_file(), Some(PathBuf::from("/music/demo.ogg")));
        open.artwork.current = Some(crate::artwork::Artwork::taken(
            "art.png".into(),
            None,
            b"art".to_vec(),
            crate::HistoryMark::default(),
        ));
        let kept = crate::recovery::read(&open.autosave().unwrap(), &[]).unwrap();
        assert_eq!(kept.path, Some(PathBuf::from("songs/demo.json")));
        assert_eq!(kept.audio, Some(PathBuf::from("/music/demo.ogg")));
        assert_eq!(kept.artwork, Some(b"art".to_vec()));
        open.saved(PathBuf::from("other/renamed.json"));
        assert_eq!(open.song_folder(), Some(PathBuf::from("other")));
        assert_eq!(open.audio_file(), Some(PathBuf::from("other/demo.ogg")));
    }

    #[test]
    fn audio_dropped_for_an_old_name_is_not_used_after_an_edit() {
        let mut open = OpenSong::new(
            Song::new(demo::song(), &[&charter_stepmania::Plugin]),
            Some(PathBuf::from("songs/demo.json")),
            Some(PathBuf::from("/music/demo.ogg")),
        );
        open.song
            .set_audio(charter_core::ResourcePath::new("other.ogg").unwrap())
            .unwrap();
        assert_eq!(open.audio_file(), Some(PathBuf::from("songs/other.ogg")));
    }

    #[test]
    fn opened_song_does_not_snapshot_its_unchanged_revision() {
        let open = OpenSong::new(Song::new(demo::song(), &[]), None, None);
        let mut snapshots = open.snapshots;
        assert_eq!(
            snapshots.check(1.0, open.song.revision(), Some(60.0)),
            DeadlineAction::Idle
        );
    }

    #[test]
    fn saving_elsewhere_copies_dropped_audio_but_not_audio_already_beside_the_chart() {
        let open = OpenSong::new(
            Song::new(demo::song(), &[]),
            Some(PathBuf::from("songs/demo.json")),
            Some(PathBuf::from("/music/demo.ogg")),
        );
        assert_eq!(
            open.audio_copy_for(Path::new("other/song.json")),
            Some((
                PathBuf::from("/music/demo.ogg"),
                PathBuf::from("other/demo.ogg")
            ))
        );
        assert_eq!(open.audio_copy_for(Path::new("/music/song.json")), None,);
    }
}
