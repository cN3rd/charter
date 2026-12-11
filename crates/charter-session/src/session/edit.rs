//! Song editing actions shared by every view.

use super::Session;
use crate::Note;
use charter_core::{LaneIndex, LayerView, TimeShift};
use charter_editor::editing::placing_at;
use charter_editor::{KeepNotes, Step, Toggled};

impl Session {
    /// Sync the open song's note-keeping policy with current settings before a song edit.
    pub(super) fn sync_keep_notes(&mut self) {
        let keep_time = self.settings.notes_keep_time;
        if let Some(song) = self.song_mut() {
            song.keep_notes(if keep_time {
                KeepNotes::InTime
            } else {
                KeepNotes::OnBeats
            });
        }
    }

    /// Finish a chord before an unrelated edit starts its own history step.
    pub(super) fn close_chord(&mut self) {
        if let Some(open) = self.open.as_mut() {
            open.typing.finish_chord(&mut open.editing.song);
        }
    }

    /// Step the cursor and stretch any held taps along with it.
    pub(super) fn move_cursor(&mut self, step: Step, by_measure: bool) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        if by_measure {
            open.editing.song.step_measure(step);
        } else {
            open.editing.song.step(step);
        }
        self.message = open
            .typing
            .stretch(&mut open.editing.song)
            .or_else(|| self.message.take());
    }

    /// Place or remove a note from a lane key press, tracking chords and held taps.
    pub(super) fn toggle_lane(&mut self, lane: LaneIndex, note: Note) {
        let playing = self.playback.is_playing();
        let input_latency = self
            .settings
            .input_latency_ms
            .seconds_at(self.playback.rate().factor());
        let Some(open) = self.open.as_mut() else {
            return;
        };
        let song = &mut open.editing.song;
        let typing = &mut open.typing;
        typing.begin_chord(song.history_step());
        let at = placing_at(song, playing.then_some(input_latency));
        let toggled = song.toggle(at, lane, note.kind());
        if matches!(toggled, Ok(Toggled::Placed)) {
            if note == Note::Tap {
                let pressed_at = playing
                    .then(|| {
                        TimeShift::from_seconds(input_latency)
                            .map(|latency| song.timing().time_at(song.cursor()) - latency)
                    })
                    .flatten();
                typing.hold(lane, at, pressed_at);
            } else {
                typing.placed();
            }
        }
        self.message = toggled.err().map(refused);
    }

    /// Release one lane key, growing a held tap during playback if needed.
    pub(super) fn lane_up(&mut self, lane: LaneIndex) {
        let playing = self.playback.is_playing();
        let input_latency = self
            .settings
            .input_latency_ms
            .seconds_at(self.playback.rate().factor());
        let Some(open) = self.open.as_mut() else {
            return;
        };
        let song = &mut open.editing.song;
        let typing = &mut open.typing;
        if playing {
            let now = TimeShift::from_seconds(input_latency)
                .map(|latency| song.timing().time_at(song.cursor()) - latency);
            self.message = now
                .and_then(|now| typing.grow(song, now, Some(lane)))
                .or_else(|| self.message.take());
        }
        typing.release_lane(lane);
    }

    /// Finish a lane-key batch and advance the cursor when auto-jump applies.
    pub(super) fn lanes_released(&mut self) {
        let auto_jump = self.settings.auto_jump;
        let playing = self.playback.is_playing();
        let Some(open) = self.open.as_mut() else {
            return;
        };
        if open.typing.release_all(&mut open.editing.song) && auto_jump && !playing {
            open.editing.song.step(Step::Later);
        }
    }

    /// Toggle visibility of the active layer between shown and hidden.
    pub(super) fn toggle_active_layer_view(&mut self) {
        let Some(song) = self.song_mut() else {
            return;
        };
        let index = song.active_layer();
        if let Some(row) = song.layers().get(index.get()) {
            let view = if row.view == LayerView::Hidden {
                LayerView::Shown
            } else {
                LayerView::Hidden
            };
            self.message = song.set_layer_view(index, view).err().map(refused);
        }
    }
}

/// User-facing reason why an edit could not be made.
pub(super) fn refused(refusal: impl std::fmt::Display) -> String {
    format!("Refused: {refusal}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::PLUGINS;
    use crate::{Action, Outcome};
    use charter_core::Tick;
    use charter_editor::{LayerIndex, OpenSong, Song};
    use charter_stepmania::demo;

    #[test]
    fn layer_handler_reports_the_rename_after_editing_the_song() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        assert!(matches!(
            session.update(Action::RenameLayer(LayerIndex::new(0), "Changed".into())),
            Some(Outcome::LayerRenamed)
        ));
        assert_eq!(session.song().unwrap().layers()[0].name, "Changed");
        assert!(session.take_requests().is_empty());
    }

    #[test]
    fn layer_edits_update_the_song_and_report_refusals() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        assert!(session.update(Action::AddLayer).is_none());
        assert_eq!(session.song().unwrap().layers().len(), 2);
        assert!(
            session
                .update(Action::RenameLayer(LayerIndex::new(0), "Layer 0".into()))
                .is_some()
        );
        assert!(
            session
                .message()
                .is_some_and(|why| why.starts_with("Refused:"))
        );
    }

    #[test]
    fn cursor_and_selection_actions_work_without_a_window() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        assert!(session.update(Action::JumpTo(Tick::new(960))).is_none());
        assert_eq!(session.song().unwrap().cursor(), Tick::new(960));
        assert!(session.update(Action::SelectAll).is_none());
        assert!(session.song().unwrap().selection().count() > 0);
        assert!(session.update(Action::ClearSelection).is_none());
        assert_eq!(session.song().unwrap().selection().count(), 0);
        assert!(session.update(Action::JumpEnd).is_none());
        let song = session.song().unwrap();
        assert_eq!(song.cursor(), song.end());
    }

    #[test]
    fn menu_action_edits_at_its_tick_and_restores_the_cursor() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        let cursor = session.song().unwrap().cursor();
        let at = Tick::new(7680);
        session.update(Action::Here(at, Box::new(Action::ToggleBookmark)));
        assert_eq!(session.song().unwrap().cursor(), cursor);
        assert!(
            session
                .song()
                .unwrap()
                .document()
                .document()
                .markers
                .iter()
                .any(|marker| marker.tick == at)
        );
    }

    #[test]
    fn menu_action_returns_its_inner_outcome() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        let cursor = session.song().unwrap().cursor();
        let edit = crate::Edit::TailBpm {
            bpm: charter_core::Bpm::try_from(137.0).unwrap(),
            merge: false,
        };
        assert!(matches!(
            session.update(Action::Here(
                Tick::new(7680),
                Box::new(Action::Timing(edit))
            )),
            Some(Outcome::TimingEdited(None))
        ));
        assert_eq!(session.song().unwrap().cursor(), cursor);
    }

    #[test]
    fn a_lane_chord_is_one_undo_step_across_frames_and_a_different_edit() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        let before = session.song().unwrap().history_step();
        session.update(Action::Toggle(LaneIndex::new(0), Note::Tap));
        session.update(Action::EndFrame {
            cursor_before: None,
            pointer_down: false,
        });
        session.update(Action::SetTimingGrid(charter_core::NoteValue::QUARTER));
        session.update(Action::Toggle(LaneIndex::new(1), Note::Tap));
        session.update(Action::LanesReleased);
        assert_eq!(session.song().unwrap().history_step(), before + 1);
        session.update(Action::Undo);
        assert_eq!(session.song().unwrap().history_step(), before);
    }

    #[test]
    fn direct_placement_is_owned_by_the_session() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        let tick = Tick::new(200_000);
        session.update(Action::Place {
            tick,
            lane: LaneIndex::new(0),
            note: Note::Tap,
        });
        assert!(
            session
                .song()
                .unwrap()
                .chart()
                .unwrap()
                .objects
                .iter()
                .any(|note| note.tick == tick)
        );
        session.update(Action::Undo);
        assert!(
            !session
                .song()
                .unwrap()
                .chart()
                .unwrap()
                .objects
                .iter()
                .any(|note| note.tick == tick)
        );
    }
}
