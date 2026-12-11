//! Playback loading and mixing results for one audio source.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::{Onset, Peaks, Volumes};

/// An audio-analysis result and the file it was computed from.
#[derive(Debug)]
pub struct OfFile<T> {
    /// Source audio file.
    pub file: PathBuf,
    /// Computed value.
    pub value: T,
}

impl<T> OfFile<T> {
    /// Result only if it belongs to the selected file.
    #[must_use]
    pub fn for_file(&self, file: Option<&Path>) -> Option<&T> {
        (Some(self.file.as_path()) == file).then_some(&self.value)
    }
}

/// Analysis results retained for the audio they describe.
#[derive(Debug, Default)]
pub struct Analysis {
    /// Waveform peaks ready for drawing.
    pub waveform: Option<OfFile<Arc<Peaks>>>,
    /// Onsets available to automatic timing.
    pub onsets: Option<OfFile<Arc<[Onset]>>>,
}

impl Analysis {
    /// Onsets only for the selected audio source.
    #[must_use]
    pub fn onsets(&self, file: Option<&Path>) -> Option<&[Onset]> {
        self.onsets.as_ref()?.for_file(file).map(AsRef::as_ref)
    }
}

/// Settings baked into the playing mix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayedAudio {
    /// Volumes used by the playing audio.
    pub volumes: Volumes,
    /// Whether clicks were mixed into it.
    pub mixed_clicks: bool,
}

/// Whether the host could load audio for playback.
#[derive(Debug, PartialEq)]
pub enum Loaded {
    /// Loaded audio duration in seconds.
    Ready(f64),
    /// Failed to load the file.
    Failed,
}

/// Load result associated with its source file.
#[derive(Debug, PartialEq)]
pub struct AudioStatus {
    /// Path whose audio the host tried to load.
    pub file: PathBuf,
    /// Result of loading.
    pub loaded: Loaded,
}

impl AudioStatus {
    /// Load result only if the source is the selected audio file.
    #[must_use]
    pub fn for_file(&self, file: Option<&Path>) -> Option<&Loaded> {
        (Some(self.file.as_path()) == file).then_some(&self.loaded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_result_for_an_old_audio_file_is_not_used() {
        let status = AudioStatus {
            file: PathBuf::from("old.ogg"),
            loaded: Loaded::Ready(2.0),
        };
        assert_eq!(status.for_file(Some(Path::new("new.ogg"))), None);
        assert_eq!(
            status.for_file(Some(Path::new("old.ogg"))),
            Some(&Loaded::Ready(2.0))
        );
    }

    #[test]
    fn analysis_result_is_hidden_after_audio_file_changes() {
        let result = OfFile {
            file: PathBuf::from("one.ogg"),
            value: 7,
        };
        assert_eq!(result.for_file(Some(Path::new("one.ogg"))), Some(&7));
        assert_eq!(result.for_file(Some(Path::new("two.ogg"))), None);
    }
}
