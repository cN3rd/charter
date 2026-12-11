//! Artwork bytes, decoded previews and undo history independent of textures.

use super::Session;
use crate::{EmbeddedArtwork, Picture, Preview, Request};
use charter_editor::Song;
use charter_editor::artwork::Artwork;
use std::path::{Path, PathBuf};

/// The preview corresponding to the current artwork history step.
#[derive(Debug)]
pub(super) enum Display {
    /// The host has not yet read the named file.
    Reading,
    /// The host decoded the picture.
    Picture(Preview),
    /// The named picture has no file yet, or could not be decoded.
    Missing(&'static str),
}

/// Decoded images are parked with the same history marks as their bytes.
#[derive(Debug, Default)]
pub(super) struct ArtworkState {
    /// Picture the panel should show or explain.
    pub(super) display: Option<Display>,
    /// Decoded pictures belonging to undoable choices.
    pub(super) parked: Vec<(charter_editor::HistoryMark, Preview)>,
    /// Stable identity of the current decoded picture for the view's texture.
    pub(super) key: u64,
}

impl Session {
    /// Preview currently corresponding to the song's artwork.
    #[must_use]
    #[expect(
        clippy::non_ascii_literal,
        reason = "the loading label ends in a typographic ellipsis"
    )]
    pub fn artwork_display(&self) -> Option<(u64, Result<&Preview, &'static str>)> {
        self.artwork.display.as_ref().map(|display| {
            let result = match display {
                Display::Reading => Err("Reading…"),
                Display::Picture(picture) => Ok(picture),
                Display::Missing(why) => Err(*why),
            };
            (self.artwork.key, result)
        })
    }

    /// Bytes to write beside the song when saving to `path`.
    #[must_use]
    pub fn artwork_write_for(&self, path: &Path) -> Option<(PathBuf, Vec<u8>)> {
        self.opened()?
            .editing
            .artwork
            .current
            .as_ref()?
            .write_for(path, self.artwork_file().as_deref())
    }

    /// The decoded image for the current artwork, if any.
    #[must_use]
    pub fn artwork_preview(&self) -> Option<&Preview> {
        match self.artwork.display.as_ref()? {
            Display::Picture(picture) => Some(picture),
            Display::Reading | Display::Missing(_) => None,
        }
    }

    /// Artwork named beside the current chart file.
    #[must_use]
    pub fn artwork_file(&self) -> Option<PathBuf> {
        self.opened()?.editing.artwork_file()
    }

    /// Replace the picture and invalidate the view's texture.
    fn show_artwork(&mut self, display: Display) {
        self.artwork.key = self.artwork.key.wrapping_add(1);
        self.artwork.display = Some(display);
    }

    /// Mark an existing unsaved picture for recovery by undo.
    pub(crate) fn park_artwork(&mut self) {
        let Some(open) = self.opened_mut() else {
            return;
        };
        let previous = open.editing.artwork.current.as_ref();
        let mark = previous
            .filter(|picture| picture.unsaved().is_some())
            .map(Artwork::mark);
        open.editing.artwork.park();
        if let Some(mark) = mark
            && let Some(Display::Picture(preview)) = self.artwork.display.take()
        {
            self.artwork.parked.retain(|(other, _)| *other != mark);
            self.artwork.parked.push((mark, preview));
        }
    }

    /// Keep artwork bytes and decoded pixels together across edits and undo.
    pub(super) fn follow_artwork(&mut self) {
        let named = self.song().and_then(|song| {
            song.document()
                .document()
                .metadata
                .artwork
                .as_ref()
                .map(ToString::to_string)
        });
        let file = self.artwork_file();
        let mark = self
            .song()
            .map_or_else(charter_editor::HistoryMark::default, Song::history_mark);
        let Some(open) = self.opened_mut() else {
            return;
        };
        let previous = open.editing.artwork.current.as_ref();
        let old_mark = previous
            .filter(|picture| picture.unsaved().is_some())
            .map(Artwork::mark);
        if !open
            .editing
            .artwork
            .follow(named.as_deref(), file.clone(), mark)
        {
            return;
        }
        if let Some(previous_mark) = old_mark
            && let Some(Display::Picture(preview)) = self.artwork.display.take()
        {
            self.artwork
                .parked
                .retain(|(other, _)| *other != previous_mark);
            self.artwork.parked.push((previous_mark, preview));
        }
        let Some(current) = self
            .opened()
            .and_then(|opened| opened.editing.artwork.current.as_ref())
        else {
            self.artwork.display = None;
            return;
        };
        let unsaved = current.unsaved().is_some();
        let current_mark = current.mark();
        let restored = unsaved
            .then(|| {
                self.artwork
                    .parked
                    .iter()
                    .position(|(saved, _)| *saved == current_mark)
            })
            .flatten()
            .map(|at| self.artwork.parked.swap_remove(at).1);
        match restored {
            Some(preview) => self.show_artwork(Display::Picture(preview)),
            None if file.is_none() => {
                self.show_artwork(Display::Missing("Shown once the song is saved"));
            }
            None => self.show_artwork(Display::Reading),
        }
        if !unsaved && let Some(file) = file {
            self.request(Request::ReadArtwork { file });
        }
    }

    /// Accept the host's decoded artwork only when it still belongs to this song.
    /// Accept the host's decoded picture only for the current artwork file.
    pub(super) fn artwork_read(&mut self, file: &Path, picture: Option<Picture>) {
        if self.artwork_file().as_deref() == Some(file)
            && let Some(open) = self.opened_mut()
            && let Some(artwork) = open.editing.artwork.current.as_mut()
            && artwork.unsaved().is_none()
        {
            artwork.read(picture.as_ref().map(|(bytes, _)| bytes.clone()));
            self.show_artwork(picture.map_or(
                Display::Missing("Not a picture beside the song"),
                |(_, preview)| Display::Picture(preview),
            ));
        }
    }

    /// Take a chosen image and preserve the image it replaced for undo.
    /// Choose an image and park the image replaced by it.
    pub(super) fn take_artwork(&mut self, name: String, picture: Picture) {
        let Some(song) = self.song_mut() else {
            self.failure = Some("Open or start a song before adding its artwork.".to_owned());
            return;
        };
        let path = match charter_core::ResourcePath::new(&name) {
            Ok(path) => path,
            Err(error) => {
                self.failure = Some(format!("{name} cannot be a song's artwork: {error}"));
                return;
            }
        };
        let metadata = charter_core::Metadata {
            artwork: Some(path),
            ..song.document().document().metadata.clone()
        };
        self.failure = song
            .set_metadata(metadata)
            .err()
            .map(|why| format!("Refused: {why}"));
        if self.failure.is_some() {
            return;
        }
        self.park_artwork();
        let mark = self
            .song()
            .map_or_else(charter_editor::HistoryMark::default, Song::history_mark);
        let artwork = Artwork::taken(name, self.artwork_file(), picture.0, mark);
        if let Some(open) = self.opened_mut() {
            open.editing.artwork.current = Some(artwork);
            open.editing.edits.retry();
            self.show_artwork(Display::Picture(picture.1));
        }
    }

    /// Use the chosen image file when the host decoded it.
    pub(super) fn use_artwork(&mut self, file: &Path, picture: Option<Picture>) {
        let Some(picture) = picture else {
            self.failure = Some(format!(
                "{} cannot be the song's artwork: it is not a PNG or JPEG picture",
                file.display()
            ));
            return;
        };
        self.take_artwork(
            file.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            picture,
        );
    }

    /// Use the cover extracted from a chosen audio file.
    pub(super) fn artwork_ripped(&mut self, file: &Path, cover: Option<(String, Picture)>) {
        let Some((extension, picture)) = cover else {
            self.failure = Some(format!(
                "{} cannot give the song's artwork: it has no cover in its tags",
                file.display()
            ));
            return;
        };
        self.take_artwork(format!("cover.{extension}"), picture);
    }

    /// Store a cover for a pending new-song draft, or apply it to an uncovered song.
    pub(crate) fn artwork_embedded(&mut self, file: &Path, extension: &str, picture: Picture) {
        if self.files.draft_audio.as_deref() == Some(file) {
            self.pending_embedded = Some(EmbeddedArtwork {
                file: file.to_path_buf(),
                extension: extension.to_owned(),
                picture,
            });
            return;
        }
        let bare = self
            .song()
            .is_some_and(|song| song.document().document().metadata.artwork.is_none());
        if bare
            && self
                .opened()
                .and_then(|open| open.editing.audio_file.as_deref())
                == Some(file)
        {
            self.take_artwork(format!("cover.{extension}"), picture);
        }
    }

    /// Show the image decoded from an autosave's original bytes.
    pub(super) fn artwork_restored(&mut self, picture: Option<Picture>) {
        if self
            .opened()
            .and_then(|open| open.editing.artwork.current.as_ref())
            .and_then(Artwork::unsaved)
            .is_some()
            && let Some((_, preview)) = picture
        {
            self.show_artwork(Display::Picture(preview));
        }
    }

    /// Resume artwork bytes kept by an autosave, pending a host decode.
    pub(crate) fn restore_artwork(&mut self, bytes: Vec<u8>) {
        if let Some(open) = self.opened_mut() {
            let name = open
                .editing
                .song
                .document()
                .document()
                .metadata
                .artwork
                .as_ref()
                .map(ToString::to_string);
            if let Some(name) = name {
                open.editing.artwork.current = Some(Artwork::taken(
                    name,
                    open.editing.artwork_file(),
                    bytes.clone(),
                    open.editing.song.history_mark(),
                ));
                self.show_artwork(Display::Missing("Shown once the song is saved"));
            }
        }
        self.request(Request::DecodeArtwork { bytes });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Answer;
    use crate::test_support::{four_taps, opened, picture};

    #[test]
    fn an_audio_file_chosen_as_artwork_gives_its_cover_saved_beside_the_song() {
        let mut session = opened(Path::new("/songs/Four/four.json"), four_taps());
        session.answer(Answer::ArtworkRipped {
            file: PathBuf::from("/music/track.flac"),
            cover: Some(("jpg".to_owned(), picture(b"jpeg"))),
        });
        assert_eq!(
            session
                .song()
                .unwrap()
                .document()
                .document()
                .metadata
                .artwork
                .as_ref()
                .map(ToString::to_string)
                .as_deref(),
            Some("cover.jpg")
        );
        assert_eq!(
            session.artwork_write_for(Path::new("/songs/Four/four.json")),
            Some((PathBuf::from("/songs/Four/cover.jpg"), b"jpeg".to_vec()))
        );
    }

    #[test]
    fn new_audio_brings_its_embedded_cover_unless_the_song_has_artwork() {
        let mut session = opened(Path::new("/songs/four.json"), four_taps());
        let audio = Path::new("/music/song.flac");
        session.answer(Answer::UsedAudio {
            file: audio.to_path_buf(),
        });
        session.answer(Answer::ArtworkEmbedded {
            file: PathBuf::from("/music/other.flac"),
            extension: "jpg".to_owned(),
            picture: picture(b"x"),
        });
        assert_eq!(
            session
                .song()
                .unwrap()
                .document()
                .document()
                .metadata
                .artwork,
            None
        );
        session.answer(Answer::ArtworkEmbedded {
            file: audio.to_path_buf(),
            extension: "jpg".to_owned(),
            picture: picture(b"jpeg"),
        });
        assert_eq!(
            session
                .song()
                .unwrap()
                .document()
                .document()
                .metadata
                .artwork
                .as_ref()
                .map(ToString::to_string)
                .as_deref(),
            Some("cover.jpg")
        );
        session.answer(Answer::ArtworkEmbedded {
            file: audio.to_path_buf(),
            extension: "png".to_owned(),
            picture: picture(b"png"),
        });
        assert_eq!(
            session
                .song()
                .unwrap()
                .document()
                .document()
                .metadata
                .artwork
                .as_ref()
                .map(ToString::to_string)
                .as_deref(),
            Some("cover.jpg")
        );
    }
}
