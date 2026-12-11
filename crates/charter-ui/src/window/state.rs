//! The state the window keeps between frames, beside the open song itself.

#[cfg_attr(
    not(test),
    expect(
        clippy::wildcard_imports,
        reason = "window submodules share one private implementation vocabulary"
    )
)]
use super::*;
use charter_editor::timing_search::TimingSearch;
use charter_session::Files;

/// A delayed paste waiting for the platform clipboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PendingPaste {
    /// Frames left before falling back to the in-memory copy.
    pub(super) wait: u8,
}

/// The Help menu's windows, each showing or not.
#[derive(Debug, Default)]
pub(super) struct HelpWindows {
    /// Whether the keyboard shortcuts are showing.
    pub(super) shortcuts: bool,
    /// Whether the About window is showing.
    pub(super) about: bool,
}

/// Lane-key typing state.
#[derive(Debug, Default)]
pub(super) struct Typing {
    /// Which lane keys are down, and which of those placed or removed a note.
    pub(super) lane_keys: keys::LaneKeys,
}

/// Decoded artwork previews retained across undo and redo.
#[derive(Debug, Default)]
pub(super) struct ArtworkPreviews {
    /// Only the last uploaded texture remains in the view.
    pub(super) current: Artwork,
}

/// Dialogs and pending answers.
#[derive(Debug, Default)]
pub(super) struct Dialogs {
    /// Whether the window asks whether to reset the timing.
    pub(super) resetting: bool,
    /// Whether installation help for a missing `FFmpeg` is open.
    pub(super) ffmpeg: bool,
    /// The dialog that starts a song, while it shows.
    pub(super) new_song: Option<new_song::Draft>,
    /// Selected row in the current import/export format question.
    pub(super) format_choice: usize,
}

impl Dialogs {
    /// Whether a question is open and needs the keyboard.
    #[expect(
        clippy::unneeded_field_pattern,
        reason = "listing every field makes new dialogs require a keyboard-gate decision"
    )]
    pub(super) const fn asking(&self, files: &Files, search: &TimingSearch) -> bool {
        let Self {
            resetting,
            ffmpeg,
            new_song,
            format_choice: _,
        } = self;
        new_song.is_some()
            || files.pending.is_asking()
            || files.restoring.is_some()
            || files.offer.is_some()
            || *resetting
            || *ffmpeg
            || files.choosing.is_some()
            || search.review().is_some()
            || matches!(search.phase(), Finding::Asking | Finding::NoGpu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use charter_editor::file_flow::FileFlow;

    #[test]
    fn pending_questions_take_keys_but_background_work_does_not() {
        let mut dialogs = Dialogs::default();
        let mut files = Files::default();
        let mut search = TimingSearch::default();
        assert!(!dialogs.asking(&files, &search));

        files.pending = FileFlow::Asking(Discard::Close);
        assert!(dialogs.asking(&files, &search));
        files.pending = FileFlow::Idle;
        dialogs.resetting = true;
        assert!(dialogs.asking(&files, &search));
        dialogs.resetting = false;
        search.start(
            PathBuf::from("song.ogg"),
            charter_core::TicksPerBeat::default(),
            Tracker::BeatThis,
        );
        search.weights_needed();
        assert!(dialogs.asking(&files, &search));
        search.gpu_missing();
        assert!(dialogs.asking(&files, &search));
        search.weights_progress(0.5);
        assert!(!dialogs.asking(&files, &search));
        // A save in flight holds the same work, but asks the user nothing, so it leaves the keys.
        files.pending = FileFlow::Saving(Discard::Close);
        assert!(!dialogs.asking(&files, &search));
    }
}
