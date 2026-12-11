//! Song editing actions shared by every view.

use super::Session;
use crate::Action;
use charter_core::TimeShift;
use charter_core::{LayerView, Tick};
use charter_editor::editing::{grow, placing_at, stretch};
use charter_editor::{KeepNotes, Toggled};
use charter_editor::{LayerIndex, Selecting, Step};

impl Session {
    /// Finish a chord before an unrelated edit starts its own history step.
    pub(super) fn close_chord(&mut self) {
        if let Some(open) = self.open.as_mut()
            && let Some(step) = open.typing.chord_since.take()
        {
            open.editing.song.merge_since(step);
        }
    }
    /// Apply a lane-key or direct placement without relying on view state.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "only key and direct-placement actions reach this handler"
    )]
    pub(super) fn update_keys(&mut self, action: Action) -> Option<Action> {
        let playing = self.playback.playing.is_some();
        let input_latency = self
            .settings
            .input_latency_ms
            .seconds_at(self.playback.rate.factor());
        let auto_jump = self.settings.auto_jump;
        let keep_time = self.settings.notes_keep_time;
        let open = self.open.as_mut()?;
        let song = &mut open.editing.song;
        let typing = &mut open.typing;
        song.keep_notes(if keep_time {
            KeepNotes::InTime
        } else {
            KeepNotes::OnBeats
        });
        match action {
            Action::Move(step) => {
                song.step(step);
                self.failure = stretch(song, &typing.holding).or_else(|| self.failure.take());
            }
            Action::MoveMeasure(step) => {
                song.step_measure(step);
                self.failure = stretch(song, &typing.holding).or_else(|| self.failure.take());
            }
            Action::FinerSnap => song.finer_snap(),
            Action::CoarserSnap => song.coarser_snap(),
            Action::Toggle(lane, note) => {
                typing
                    .chord_since
                    .get_or_insert_with(|| song.history_step());
                let at = placing_at(song, playing.then_some(input_latency));
                let toggled = song.toggle(at, lane, note.kind());
                if matches!(toggled, Ok(Toggled::Placed)) {
                    typing.placed = true;
                    if note == crate::Note::Tap {
                        typing.holding.push((lane, at));
                        if playing {
                            let now = song.timing().time_at(song.cursor()).seconds();
                            typing.pressed.push((lane, now - input_latency));
                        }
                    }
                }
                self.failure = toggled.err().map(refused);
            }
            Action::LaneUp(lane) => {
                if playing {
                    let now = TimeShift::from_seconds(input_latency)
                        .map(|latency| song.timing().time_at(song.cursor()) - latency);
                    let held: Vec<_> = typing
                        .holding
                        .iter()
                        .copied()
                        .filter(|(held, _)| *held == lane)
                        .collect();
                    self.failure = now
                        .and_then(|now| grow(song, &held, &typing.pressed, now))
                        .or_else(|| self.failure.take());
                }
                typing.holding.retain(|(held, _)| *held != lane);
                typing.pressed.retain(|(held, _)| *held != lane);
            }
            Action::LanesReleased => {
                if let Some(step) = typing.chord_since.take() {
                    song.merge_since(step);
                }
                if std::mem::take(&mut typing.placed) && auto_jump && !playing {
                    song.step(Step::Later);
                }
            }
            Action::Undo => {
                *typing = super::Typing::default();
                self.failure = song.undo().err().map(refused);
            }
            Action::Redo => {
                *typing = super::Typing::default();
                self.failure = song.redo().err().map(refused);
            }
            Action::Place { tick, lane, note } => {
                self.failure = song.toggle(tick, lane, note.kind()).err().map(refused);
            }
            Action::Stretch { lane, from, to } => {
                self.failure = song.stretch(lane, from, to).err().map(refused);
            }
            other => return Some(other),
        }
        None
    }
    /// Apply cursor jumps and selection changes without a drawing context.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "only navigation actions are dispatched here"
    )]
    pub(super) fn update_navigation(&mut self, action: &Action) {
        let Some(song) = self.song_mut() else {
            return;
        };
        match action {
            Action::JumpTo(tick) => song.jump_to(*tick),
            Action::JumpEnd => song.jump_to(song.end()),
            Action::JumpSection(step) => {
                if let Some(tick) = song.section_from(*step) {
                    song.jump_to(tick);
                }
            }
            Action::Select(Some(note), how) => song.select([note.clone()], *how),
            Action::Select(None, Selecting::Replace) | Action::ClearSelection => {
                song.clear_selection();
            }
            Action::SelectBetween {
                from_tick,
                to_tick,
                from_lane,
                to_lane,
                how,
            } => song.select_between(*from_tick..=*to_tick, *from_lane..=*to_lane, *how),
            Action::SelectAll => song.select_all(),
            Action::SelectLane(lane) => song.select_between(
                Tick::new(i32::MIN)..=Tick::new(i32::MAX),
                *lane..=*lane,
                Selecting::Replace,
            ),
            _ => {}
        }
    }

    /// Apply a layer edit, returning only actions requiring a view reaction.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "only layer actions are dispatched here"
    )]
    pub(super) fn update_layer(&mut self, action: Action) -> Option<Action> {
        let song = self.song_mut()?;
        let mut failure = None;
        match &action {
            Action::AddLayer => failure = song.add_layer().err().map(refused),
            Action::SetActiveLayer(index) => song.set_active_layer(*index),
            Action::StepLayer(step) => {
                let active = song.active_layer();
                song.set_active_layer(LayerIndex::new(match step {
                    Step::Earlier => active.get().saturating_sub(1),
                    Step::Later => active.get().saturating_add(1),
                }));
            }
            Action::MoveSelectionToLayer(index) => {
                failure = song.move_selection_to_layer(*index).err().map(refused);
            }
            Action::SelectLayer(index) => song.select_layer(*index),
            Action::SetLayerView(index, view) => {
                failure = song.set_layer_view(*index, *view).err().map(refused);
            }
            Action::SoloLayer(index) => failure = song.solo_layer(*index).err().map(refused),
            Action::SetLayerLocked(index, locked) => {
                failure = song.set_layer_locked(*index, *locked).err().map(refused);
            }
            Action::RecolourLayer(index, colour) => {
                failure = song.recolour_layer(*index, *colour).err().map(refused);
            }
            Action::RenameLayer(index, name) => {
                failure = song.rename_layer(*index, name).err().map(refused);
            }
            Action::MoveLayer { from, to } => {
                failure = song.move_layer(*from, *to).err().map(refused);
            }
            Action::MergeActiveLayer => {
                failure = song
                    .merge_layer_down(song.active_layer())
                    .err()
                    .map(refused);
            }
            Action::MergeLayer(index) => {
                failure = song.merge_layer_down(*index).err().map(refused);
            }
            Action::DeleteLayer(index, notes) => {
                failure = song.delete_layer(*index, *notes).err().map(refused);
            }
            Action::CopyLayerToChart { layer, chart } => {
                failure = match song.copy_layer_to_chart(*layer, *chart) {
                    Ok(0) => None,
                    Ok(skipped) => Some(format!("{skipped} overlapping notes skipped")),
                    Err(why) => Some(refused(why)),
                };
            }
            Action::ToggleActiveLayerView => {
                let index = song.active_layer();
                if let Some(row) = song.layers().get(index.get()) {
                    let view = if row.view == LayerView::Hidden {
                        LayerView::Shown
                    } else {
                        LayerView::Hidden
                    };
                    failure = song.set_layer_view(index, view).err().map(refused);
                }
            }
            Action::OpenChart(index) => {
                song.open_chart(*index);
                if let Some(open) = self.open.as_mut() {
                    open.typing = super::Typing::default();
                }
            }
            _ => return Some(action),
        }
        self.failure = failure;
        matches!(action, Action::RenameLayer(..) | Action::OpenChart(_)).then_some(action)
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
    use charter_editor::{OpenSong, Song};
    use charter_stepmania::demo;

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
                .failure()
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
    fn a_lane_chord_is_one_undo_step_across_frames_and_a_different_edit() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        let before = session.song().unwrap().history_step();
        session.update(Action::Toggle(
            charter_core::LaneIndex::new(0),
            crate::Note::Tap,
        ));
        session.update(Action::EndFrame {
            cursor_before: None,
            pointer_down: false,
        });
        session.update(Action::SetTimingGrid(charter_core::NoteValue::QUARTER));
        session.update(Action::Toggle(
            charter_core::LaneIndex::new(1),
            crate::Note::Tap,
        ));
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
            lane: charter_core::LaneIndex::new(0),
            note: crate::Note::Tap,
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
