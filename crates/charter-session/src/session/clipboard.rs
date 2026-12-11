//! Clipboard-backed note edits.

use super::Session;
use super::edit::refused;
use crate::Clipped;
use charter_core::{LaneOffset, Tick, TickOffset};

impl Session {
    /// Copy selected notes to the local and outgoing system clipboards.
    pub(super) fn copy(&mut self) {
        let Some(song) = self.song() else {
            return;
        };
        let copied = song.copied();
        if copied.is_empty() {
            return;
        }
        let clipped = Clipped {
            charter_notes: copied,
        };
        self.clipboard.out = serde_json::to_string(&clipped).ok();
        self.clipboard.clip = clipped.charter_notes;
    }

    /// Copy selected notes and delete them from the open chart.
    pub(super) fn cut(&mut self) {
        self.copy();
        if let Some(song) = self.song_mut() {
            self.message = song.delete_selection().err().map(refused);
        }
    }

    /// Paste the external notes when given, or the last locally copied notes.
    pub(super) fn paste(&mut self, text: Option<&str>, at: Option<Tick>) {
        let external = if let Some(text) = text {
            let Ok(clipped) = serde_json::from_str::<Clipped>(text) else {
                self.message =
                    Some("The clipboard holds no notes: copy some first (Ctrl+C).".to_owned());
                return;
            };
            Some(clipped.charter_notes)
        } else {
            None
        };
        let Some((song, clipboard)) = self.song_and_clipboard() else {
            return;
        };
        let clip = external.as_deref().unwrap_or(&clipboard.clip);
        if clip.is_empty() {
            self.message = Some("Nothing to paste: copy some notes first (Ctrl+C).".to_owned());
            return;
        }
        match song.paste(clip, at.unwrap_or_else(|| song.cursor())) {
            Ok(0) => self.message = Some("Nothing pasted: every place is taken.".to_owned()),
            Ok(_) => {}
            Err(why) => self.message = Some(refused(why)),
        }
    }

    /// Duplicate selected notes after their final end.
    pub(super) fn duplicate(&mut self) {
        let Some(song) = self.song_mut() else {
            return;
        };
        let last = song.chart().and_then(|chart| {
            chart
                .objects
                .iter()
                .filter(|object| song.is_selected(object))
                .filter_map(|object| object.shape.end(object.tick))
                .max()
        });
        let step = song
            .document()
            .document()
            .ticks_per_beat
            .note_length(song.snap());
        let (Some(last), Some(step)) = (last, step) else {
            return;
        };
        let Some(at) = last.next_on(step) else {
            return;
        };
        self.message = match song.duplicate_selection(at) {
            Ok(0) => Some("Nothing duplicated: every place is taken.".to_owned()),
            Ok(_) => None,
            Err(why) => Some(refused(why)),
        };
    }

    /// Shift selected notes by `snaps` snap lines and `lanes` columns.
    pub(super) fn shift_selection(&mut self, snaps: i32, lanes: LaneOffset) {
        let Some(song) = self.song_mut() else {
            return;
        };
        let step = song
            .document()
            .document()
            .ticks_per_beat
            .note_length(song.snap())
            .map_or(0, |step| i64::from(u32::from(step)));
        let ticks = i64::from(snaps).saturating_mul(step);
        self.message = song
            .move_selection(TickOffset::new(ticks), lanes)
            .err()
            .map(refused);
    }
}

#[cfg(test)]
mod tests {
    use super::super::Session;
    use crate::test_support::PLUGINS;
    use crate::{Action, Answer};
    use charter_core::{LaneIndex, Position, Tick};
    use charter_editor::{ChartIndex, LayerIndex, OpenSong, Song};
    use charter_stepmania::demo;
    use proptest::prelude::*;
    use std::path::Path;

    fn request_clipboard(session: &mut Session, at: Tick) -> crate::Ticket {
        assert!(session.update(Action::PasteHere(at)).is_none());
        let requests = session.take_requests();
        let [crate::Request::ReadClipboard { ticket }] = requests.as_slice() else {
            panic!("a menu paste must request clipboard text");
        };
        *ticket
    }

    #[test]
    fn copying_a_layer_to_another_chart_is_one_undo_step() {
        let mut session = Session::new(PLUGINS);
        session.answer(Answer::OpenedDemo);
        session.update(Action::AddLayer);
        let before = session.song().unwrap().document().to_json().unwrap();
        session.update(Action::CopyLayerToChart {
            layer: LayerIndex::new(1),
            chart: ChartIndex::new(1),
        });
        assert_ne!(
            session.song().unwrap().document().to_json().unwrap(),
            before
        );
        session.update(Action::Undo);
        assert_eq!(
            session.song().unwrap().document().to_json().unwrap(),
            before
        );
    }

    proptest! {
        #![proptest_config(crate::proptest_config())]

        #[test]
        fn arbitrary_external_clipboard_text_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..4096)) {
            let text = String::from_utf8_lossy(&bytes);
            let mut session = crate::test_support::opened(Path::new("four.json"), crate::test_support::four_taps());
            session.update(Action::Paste(Some(text.into_owned())));
            prop_assert!(
                session.song()
                    .is_some_and(|song| song.document().to_json().is_ok())
            );
        }
    }

    #[test]
    fn a_pattern_places_its_steps_from_the_lane_and_moves_the_cursor_past_it() {
        let mut session =
            crate::test_support::opened(Path::new("four.json"), crate::test_support::four_taps());
        session.update(Action::JumpTo(Tick::new(1920)));
        let steps: &'static [u16] = &[0, 1, 2, 0, 1, 2];
        session.update(Action::Pattern {
            steps,
            per_beat: 4,
            lane: LaneIndex::new(2),
        });
        assert_eq!(session.message(), None);
        let song = session.song().unwrap();
        let lanes: Vec<(i64, u16)> = song
            .chart()
            .unwrap()
            .objects
            .iter()
            .filter(|object| object.tick >= Tick::new(1920))
            .filter_map(|object| match object.position {
                Position::Lane { index, .. } => Some((i64::from(object.tick), u16::from(index))),
                Position::Plane { .. } => None,
            })
            .collect();
        assert_eq!(
            lanes,
            [
                (1920, 2),
                (2160, 3),
                (2400, 0),
                (2640, 2),
                (2880, 3),
                (3120, 0)
            ]
        );
        assert_eq!(song.cursor(), Tick::new(3360));
    }

    #[test]
    fn a_pattern_wraps_each_step_around_a_two_lane_chart() {
        let mut document: serde_json::Value =
            serde_json::from_slice(&crate::test_support::four_taps()).unwrap();
        document["charts"][0]["lanes"] = serde_json::json!(2);
        document["charts"][0]["objects"] = serde_json::json!([]);
        let mut session = crate::test_support::opened(
            Path::new("two.json"),
            serde_json::to_vec(&document).unwrap(),
        );
        assert!(session.song().unwrap().read_only().is_none());
        session.update(Action::JumpTo(Tick::new(1920)));
        session.update(Action::Pattern {
            steps: &[0, 1, 2, 0, 1, 2],
            per_beat: 4,
            lane: LaneIndex::new(1),
        });
        assert_eq!(session.message(), None);
        let song = session.song().unwrap();
        let placed: Vec<_> = song
            .chart()
            .unwrap()
            .objects
            .iter()
            .map(|object| {
                let Position::Lane { index, .. } = object.position else {
                    panic!("the pattern places lane notes");
                };
                (object.tick, u16::from(index))
            })
            .collect();
        assert_eq!(
            placed,
            [
                (Tick::new(1920), 1),
                (Tick::new(2160), 0),
                (Tick::new(2400), 1),
                (Tick::new(2640), 1),
                (Tick::new(2880), 0),
                (Tick::new(3120), 1),
            ]
        );
        assert_eq!(song.cursor(), Tick::new(3360));
    }

    #[test]
    fn copying_and_pasting_selected_notes_uses_session_clipboard() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        session.update(Action::SelectAll);
        assert!(session.update(Action::Copy).is_none());
        assert!(!session.clipboard.clip.is_empty());
        assert!(session.clipboard.out.is_some());
        let before = session.song().unwrap().chart().unwrap().objects.len();
        session.update(Action::JumpTo(Tick::new(7680)));
        assert!(session.update(Action::Paste(None)).is_none());
        assert!(session.song().unwrap().chart().unwrap().objects.len() > before);
    }

    #[test]
    fn requested_clipboard_reply_pastes_at_the_captured_target_or_uses_local_copy() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        session.update(Action::SelectAll);
        session.update(Action::Copy);
        session.update(Action::ClearSelection);
        let cursor = session.song().unwrap().cursor();
        let ticket = request_clipboard(&mut session, Tick::new(200_000));
        session.answer(Answer::ClipboardRead { ticket, text: None });
        assert_eq!(session.song().unwrap().cursor(), cursor);
        assert!(
            session
                .song()
                .unwrap()
                .chart()
                .unwrap()
                .objects
                .iter()
                .any(|note| note.tick == Tick::new(200_000))
        );
    }

    #[test]
    fn empty_native_clipboard_text_falls_back_to_copied_notes() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        session.update(Action::SelectAll);
        session.update(Action::Copy);
        let ticket = request_clipboard(&mut session, Tick::new(200_000));
        session.answer(Answer::ClipboardRead {
            ticket,
            text: Some(String::new()),
        });
        assert!(
            session
                .song()
                .unwrap()
                .chart()
                .unwrap()
                .objects
                .iter()
                .any(|note| note.tick == Tick::new(200_000))
        );
    }

    #[test]
    fn an_ordinary_local_paste_cancels_a_waiting_targeted_paste() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        session.update(Action::SelectAll);
        session.update(Action::Copy);
        session.update(Action::ClearSelection);
        let ticket = request_clipboard(&mut session, Tick::new(200_000));
        session.update(Action::JumpTo(Tick::new(100_000)));
        session.update(Action::Paste(None));
        assert!(session.clipboard_ticket().is_none());
        session.answer(Answer::ClipboardRead { ticket, text: None });
        assert!(
            session
                .song()
                .unwrap()
                .chart()
                .unwrap()
                .objects
                .iter()
                .any(|note| note.tick == Tick::new(100_000))
        );
        assert!(
            !session
                .song()
                .unwrap()
                .chart()
                .unwrap()
                .objects
                .iter()
                .any(|note| note.tick == Tick::new(200_000))
        );
    }

    #[test]
    fn manual_paste_supersedes_proactive_read_and_ignores_its_late_reply() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        session.update(Action::SelectAll);
        session.update(Action::Copy);
        let text = session.take_clipboard_text().unwrap();
        let ticket = request_clipboard(&mut session, Tick::new(200_000));
        session.update(Action::JumpTo(Tick::new(100_000)));
        session.update(Action::Paste(Some(text)));
        assert!(
            session
                .song()
                .unwrap()
                .chart()
                .unwrap()
                .objects
                .iter()
                .any(|note| note.tick == Tick::new(100_000))
        );
        session.answer(Answer::ClipboardRead { ticket, text: None });
        assert!(
            !session
                .song()
                .unwrap()
                .chart()
                .unwrap()
                .objects
                .iter()
                .any(|note| note.tick == Tick::new(200_000))
        );
    }

    #[test]
    fn a_paste_reply_for_a_replaced_song_does_not_edit_its_successor() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        session.update(Action::SelectAll);
        session.update(Action::Copy);
        let ticket = request_clipboard(&mut session, Tick::new(200_000));
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        let before = session.song().unwrap().chart().unwrap().objects.len();
        session.answer(Answer::ClipboardRead { ticket, text: None });
        assert_eq!(
            session.song().unwrap().chart().unwrap().objects.len(),
            before
        );
    }

    #[test]
    fn replaced_clipboard_request_cannot_complete_a_new_target_in_the_same_song() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        session.update(Action::SelectAll);
        session.update(Action::Copy);
        let old = request_clipboard(&mut session, Tick::new(100_000));
        let current = request_clipboard(&mut session, Tick::new(200_000));
        assert_ne!(old, current);
        session.answer(Answer::ClipboardRead {
            ticket: old,
            text: None,
        });
        assert!(
            !session
                .song()
                .unwrap()
                .chart()
                .unwrap()
                .objects
                .iter()
                .any(|note| note.tick == Tick::new(200_000))
        );
        session.answer(Answer::ClipboardRead {
            ticket: current,
            text: None,
        });
        assert!(
            session
                .song()
                .unwrap()
                .chart()
                .unwrap()
                .objects
                .iter()
                .any(|note| note.tick == Tick::new(200_000))
        );
    }

    #[test]
    fn unrecognised_clipboard_text_does_not_paste_stale_notes() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        session.update(Action::SelectAll);
        session.update(Action::Copy);
        let before = session.song().unwrap().chart().unwrap().objects.len();
        assert!(
            session
                .update(Action::Paste(Some("not notes".into())))
                .is_none()
        );
        assert_eq!(
            session.song().unwrap().chart().unwrap().objects.len(),
            before
        );
        assert_eq!(
            session.message(),
            Some("The clipboard holds no notes: copy some first (Ctrl+C).")
        );
    }

    #[test]
    fn huge_negative_snap_shift_refuses_instead_of_wrapping_forward() {
        let mut session =
            crate::test_support::opened(Path::new("four.json"), crate::test_support::four_taps());
        let before = session.song().unwrap().chart().unwrap().objects.clone();
        session.update(Action::SelectAll);
        session.update(Action::ShiftSelection {
            snaps: i32::MIN,
            lanes: charter_core::LaneOffset::new(0),
        });
        assert_eq!(session.song().unwrap().chart().unwrap().objects, before);
        assert!(
            session
                .message()
                .is_some_and(|why| why.starts_with("Refused:"))
        );
    }
}
