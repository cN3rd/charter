//! State that starts and ends with a single open song.

use super::{ArtworkPreviews, PendingPaste, Typing, Zoom, notefield, panels, timing_panel};

/// Per-song drawing state, discarded when the session installs another song.
#[derive(Debug)]
pub(super) struct SongView {
    /// Session song identity this view was built for.
    pub(super) generation: u64,
    /// Decoded artwork and textures belonging to this song.
    pub(super) artwork: ArtworkPreviews,
    /// Held lane keys and their in-progress chord.
    pub(super) typing: Typing,
    /// Paste waiting for the system clipboard.
    pub(super) pasting: Option<PendingPaste>,
    /// Current notefield zoom.
    pub(super) zoom: Zoom,
    /// Notefield gesture, scrolling, and paint order.
    pub(super) notefield: notefield::State,
    /// Text being edited in the timing section.
    pub(super) timing_drafts: timing_panel::Drafts,
    /// Text being edited in the song panel.
    pub(super) song_drafts: panels::SongDrafts,
    /// Section name being edited.
    pub(super) section_draft: Option<String>,
}

impl SongView {
    /// Starts all view state afresh for the installed song.
    pub(super) fn new(generation: u64, zoom: Zoom) -> Self {
        Self {
            generation,
            artwork: ArtworkPreviews::default(),
            typing: Typing::default(),
            pasting: None,
            zoom,
            notefield: notefield::State::default(),
            timing_drafts: timing_panel::Drafts::default(),
            song_drafts: panels::SongDrafts::default(),
            section_draft: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::window::test_support::*;

    #[test]
    fn opening_a_second_song_forgets_the_first_songs_pending_state() {
        let mut app = Editor::new(PLUGINS);
        app.apply(Action::OpenDemo);
        let first = app.window.open.as_mut().unwrap();
        first.pasting = Some(PendingPaste { wait: 2 });
        app.apply(Action::SaveAs);
        app.apply(Action::Toggle(LaneIndex::new(0), Note::Tap));
        assert!(app.session.opened().unwrap().typing.chord_since.is_some());
        assert!(!app.session.opened().unwrap().typing.holding.is_empty());
        assert_eq!(
            app.session.opened().unwrap().saving,
            Some(Saving::Elsewhere)
        );
        let first_model = app.session.recovery().unwrap().0;
        let next_revision = first_model.song.revision() + 1;
        assert_eq!(
            first_model.edits.check(0.0, next_revision, Some(60.0)),
            charter_editor::DeadlineAction::Wait(60.0)
        );
        for name in ["first.png", "second.png"] {
            app.answer(Answer::UsedArtwork {
                file: PathBuf::from(name),
                picture: Some((
                    b"image".to_vec(),
                    charter_session::Preview {
                        size: [1, 1],
                        rgba: vec![0; 4],
                    },
                )),
            });
        }
        assert!(
            !app.session
                .opened()
                .unwrap()
                .editing
                .artwork
                .parked
                .is_empty()
        );

        app.apply(Action::OpenDemo);
        app.apply(Action::AnswerSaveChanges(
            charter_editor::file_flow::SaveDecision::DontSave,
        ));

        let second = app.window.open.as_mut().unwrap();
        assert_eq!(app.session.opened().unwrap().typing.chord_since, None);
        assert!(app.session.opened().unwrap().typing.holding.is_empty());
        assert_eq!(second.pasting, None);
        assert_eq!(app.session.opened().unwrap().saving, None);
        let second_model = app.session.recovery().unwrap().0;
        let revision = second_model.song.revision();
        assert_eq!(
            second_model.edits.check(1.0, revision + 1, Some(60.0)),
            charter_editor::DeadlineAction::Wait(60.0)
        );
        assert!(second_model.artwork.parked.is_empty());
        assert_eq!(
            second_model.snapshots.check(1.0, revision, Some(60.0)),
            charter_editor::DeadlineAction::Idle
        );
    }
}
