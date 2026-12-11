//! Artwork bytes and history belonging to an open song, independent of its preview.

use std::path::{Path, PathBuf};

use crate::HistoryMark;

/// Artwork named in a song, with bytes available for a save or recovery.
#[derive(Debug)]
pub struct Artwork {
    /// Filename named by the song.
    name: String,
    /// Path read from disk when present.
    file: Option<PathBuf>,
    /// History step that chose this picture.
    mark: HistoryMark,
    /// Encoded original image bytes.
    bytes: Option<Vec<u8>>,
    /// Whether the bytes still need writing.
    unsaved: bool,
}

impl Artwork {
    /// Create artwork named by an opened song.
    #[must_use]
    pub fn named(name: &str, file: Option<&Path>) -> Self {
        Self {
            name: name.to_owned(),
            file: file.map(Path::to_path_buf),
            mark: HistoryMark::default(),
            bytes: None,
            unsaved: false,
        }
    }

    /// Create artwork chosen by the user but not saved yet.
    #[must_use]
    pub const fn taken(
        name: String,
        file: Option<PathBuf>,
        bytes: Vec<u8>,
        mark: HistoryMark,
    ) -> Self {
        Self {
            name,
            file,
            mark,
            bytes: Some(bytes),
            unsaved: true,
        }
    }

    /// Name of the artwork file.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// File currently named by the song.
    #[must_use]
    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// Revision that chose these bytes.
    #[must_use]
    pub const fn mark(&self) -> HistoryMark {
        self.mark
    }

    /// Accept a read result unless unsaved chosen bytes take precedence.
    pub fn read(&mut self, bytes: Option<Vec<u8>>) {
        if !self.unsaved {
            self.bytes = bytes;
        }
    }

    /// Bytes still to be written beside the song.
    #[must_use]
    pub fn unsaved(&self) -> Option<&[u8]> {
        self.bytes.as_deref().filter(|_| self.unsaved)
    }

    /// Mark the pending bytes as successfully saved.
    pub const fn saved(&mut self) {
        self.unsaved = false;
    }

    /// Destination and bytes when this save must copy the artwork.
    #[must_use]
    pub fn write_for(&self, path: &Path, now: Option<&Path>) -> Option<(PathBuf, Vec<u8>)> {
        let to = path.parent()?.join(&self.name);
        let bytes = self.bytes.as_ref()?;
        (self.unsaved || now != Some(to.as_path())).then(|| (to, bytes.clone()))
    }
}

/// Artwork for one open song, including chosen pictures parked by undo.
#[derive(Debug, Default)]
pub struct Pictures {
    /// Artwork currently named by the song.
    pub current: Option<Artwork>,
    /// Artwork file named when the song was opened or last saved.
    pub on_disk: Option<PathBuf>,
    /// Chosen pictures from other history steps.
    pub parked: Vec<Artwork>,
}

impl Pictures {
    /// Whether saving may replace this previously owned file.
    #[must_use]
    pub fn may_replace(&self, file: &Path) -> bool {
        self.on_disk.as_deref() == Some(file)
    }

    /// Park unsaved bytes for a later redo.
    pub fn park(&mut self) {
        if let Some(artwork) = self.current.take()
            && artwork.unsaved().is_some()
        {
            self.parked.retain(|other| other.mark() != artwork.mark());
            self.parked.push(artwork);
        }
    }

    /// Track the artwork named by this history step; true if its identity changed.
    pub fn follow(&mut self, name: Option<&str>, file: Option<PathBuf>, mark: HistoryMark) -> bool {
        let Some(name) = name else {
            let changed = self.current.is_some();
            self.park();
            return changed;
        };
        let restored = self
            .parked
            .iter()
            .position(|artwork| artwork.name() == name && artwork.mark() == mark);
        if self.current.as_ref().is_some_and(|artwork| {
            artwork.name() == name
                && artwork.file() == file.as_deref()
                && (artwork.mark() == mark || restored.is_none())
        }) {
            return false;
        }
        self.park();
        self.current = if let Some(at) = self
            .parked
            .iter()
            .position(|artwork| artwork.name() == name && artwork.mark() == mark)
        {
            let mut artwork = self.parked.swap_remove(at);
            artwork.file = file;
            Some(artwork)
        } else {
            Some(Artwork::named(name, file.as_deref()))
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Song, demo};

    #[test]
    fn chosen_bytes_survive_undo_and_redo_even_with_the_same_name() {
        let mut song = Song::new(demo::song(), &[&charter_stepmania::Plugin]);
        song.add_layer().unwrap();
        let first = song.history_mark();
        song.add_layer().unwrap();
        let second = song.history_mark();
        let mut state = Pictures {
            current: Some(Artwork::taken(
                "cover.png".into(),
                None,
                b"A".to_vec(),
                first,
            )),
            ..Pictures::default()
        };
        state.park();
        state.current = Some(Artwork::taken(
            "cover.png".into(),
            None,
            b"B".to_vec(),
            second,
        ));
        assert!(state.follow(Some("cover.png"), None, first));
        assert_eq!(
            state.current.as_ref().and_then(Artwork::unsaved),
            Some(&b"A"[..])
        );
        assert!(state.follow(Some("cover.png"), None, second));
        assert_eq!(
            state.current.as_ref().and_then(Artwork::unsaved),
            Some(&b"B"[..])
        );
    }

    #[test]
    fn read_cannot_overwrite_pending_bytes_and_save_clears_pending() {
        let file = Path::new("/songs/cover.png");
        let mut art = Artwork::taken(
            "cover.png".into(),
            Some(file.into()),
            b"new".to_vec(),
            HistoryMark::default(),
        );
        art.read(Some(b"old".to_vec()));
        assert_eq!(
            art.write_for(Path::new("/songs/chart.json"), Some(file))
                .unwrap()
                .1,
            b"new"
        );
        art.saved();
        assert_eq!(art.unsaved(), None);
        art.read(Some(b"disk".to_vec()));
        assert_eq!(
            art.write_for(Path::new("/other/chart.json"), Some(file))
                .unwrap()
                .1,
            b"disk"
        );
    }

    #[test]
    fn read_artwork_is_copied_only_after_read_and_only_to_a_new_folder() {
        let old = Path::new("/a/art.png");
        let mut art = Artwork::named("art.png", Some(old));
        assert_eq!(art.write_for(Path::new("/b/song.json"), Some(old)), None);
        art.read(Some(b"png".to_vec()));
        assert_eq!(art.write_for(Path::new("/a/song.json"), Some(old)), None);
        assert_eq!(
            art.write_for(Path::new("/b/song.json"), Some(old)),
            Some((PathBuf::from("/b/art.png"), b"png".to_vec()))
        );
        art.read(None);
        assert_eq!(art.write_for(Path::new("/b/song.json"), Some(old)), None);
        art.read(Some(b"found".to_vec()));
        assert_eq!(
            art.write_for(Path::new("/b/song.json"), Some(old)),
            Some((PathBuf::from("/b/art.png"), b"found".to_vec()))
        );
    }
}
