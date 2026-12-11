//! Song timing, markers and automatic timing requests.

use super::Session;
use super::edit::refused;
use crate::{Action, Request};
use charter_core::{Origin, Tick};
use charter_editor::KeepNotes;
use charter_editor::editing::{fresh_timing, nudge_bpm};
use charter_editor::timing_search::Finding;

impl Session {
    /// Continue or decline the offered weights download.
    pub(super) fn answer_weights(&mut self, accept: bool) {
        if self.search.phase() != Finding::Asking {
            return;
        }
        if accept {
            self.search.download();
            if let Some(ticket) = self.timing_ticket {
                self.request(Request::DownloadWeights { ticket });
            }
        } else {
            self.search.decline();
            self.timing_ticket = None;
        }
    }

    /// Continue or decline the offered CPU timing search.
    pub(super) fn answer_cpu(&mut self, accept: bool) {
        if self.search.phase() != Finding::NoGpu {
            return;
        }
        if accept {
            self.search.on_cpu();
            if let Some(ticket) = self.timing_ticket {
                self.request(Request::FindTimingOnCpu { ticket });
            }
        } else {
            self.search.decline();
            self.timing_ticket = None;
        }
    }
    /// Apply or discard a timing search result against the song it belongs to.
    pub(super) fn review_found_timing(&mut self, use_it: bool) {
        let open = self.opened().and_then(|open| {
            open.editing
                .audio_file()
                .map(|file| (file, open.editing.song.document().document().ticks_per_beat))
        });
        match self.search.decide(
            use_it,
            open.as_ref()
                .map(|(file, resolution)| (file.as_path(), *resolution)),
        ) {
            Some(Err(())) => {
                self.failure = Some(
                    "The timing found no longer fits the open song, so it was not used".into(),
                );
            }
            Some(Ok(accepted)) => {
                if let Some(song) = self.song_mut() {
                    self.failure = Some(match song.replace_timing(accepted) {
                        Ok(()) => found_message(song),
                        Err(refusal) => format!("The timing found was refused: {refusal}"),
                    });
                }
            }
            None => {}
        }
    }
    /// Apply timing and marker edits and queue an automatic timing search.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "this handler receives only timing and marker actions"
    )]
    pub(super) fn update_timing(&mut self, action: Action) -> Option<Action> {
        if let Action::FindTiming(tracker) = action {
            if self.search.phase() != Finding::Idle {
                return None;
            }
            let Some((file, ticks_per_beat)) = self.opened().and_then(|open| {
                open.editing
                    .audio_file()
                    .map(|file| (file, open.editing.song.document().document().ticks_per_beat))
            }) else {
                self.failure = Some("Finding the timing needs the song's audio".to_owned());
                return None;
            };
            if self.search.start(file.clone(), ticks_per_beat, tracker) {
                let ticket = self.mint_ticket();
                self.timing_ticket = Some(ticket);
                self.request(Request::FindTiming {
                    ticket,
                    file,
                    ticks_per_beat,
                    tracker,
                });
            }
            return None;
        }
        let keep_time = self.settings.notes_keep_time;
        let song = self.song_mut()?;
        song.keep_notes(if keep_time {
            KeepNotes::InTime
        } else {
            KeepNotes::OnBeats
        });
        if let Action::Timing(edit) = &action {
            let refusal = edit.apply(song).err();
            self.timing_refusal = refusal;
            return Some(action);
        }
        let failure = match &action {
            Action::SetBpmAt(tick, bpm) => song.set_bpm_at(*tick, *bpm).err().map(refused),
            Action::MovePointTo(tick, seconds) => {
                song.move_point_to(*tick, *seconds).err().map(refused)
            }
            Action::SetMetadata(metadata) => song
                .set_metadata(metadata.as_ref().clone())
                .err()
                .map(refused),
            Action::SetSetting { scope, key, value } => song
                .set_setting(*scope, key, value.clone())
                .err()
                .map(refused),
            Action::SetMeterAt(tick, meter) => song.set_meter_at(*tick, *meter).err().map(refused),
            Action::RemoveTimingAt(tick) => song.remove_timing_at(*tick).err().map(refused),
            Action::SetOffset(offset) => song.set_offset(*offset).err().map(refused),
            Action::AddBpm => song.add_bpm_change().err().map(refused),
            Action::ImportTiming(timing) => song
                .replace_timing(timing.as_ref().clone())
                .err()
                .map(refused),
            Action::ResetTiming => song.replace_timing(fresh_timing()).err().map(refused),
            Action::NudgeOffset(by) => {
                let moved = song.timing().time_at(Tick::new(0)).seconds() + by;
                match Origin::nearest(moved) {
                    Ok(offset) => song.set_offset(offset).err().map(refused),
                    Err(_) => Some(format!("{moved} s is not an offset")),
                }
            }
            Action::MoveTiming { from, to } => song.move_timing_at(*from, *to).err().map(refused),
            Action::MoveMarker { key, to } => song.move_marker(key, *to).err().map(refused),
            Action::ToggleBookmark => song.toggle_bookmark().err().map(refused),
            Action::NudgeBpm(by) => nudge_bpm(song, *by),
            Action::SetSection(text) => song.set_section(text).err().map(refused),
            Action::RemoveMarker(key) => song.remove_marker(key).err().map(refused),
            _ => return Some(action),
        };
        self.failure = failure;
        None
    }
}

/// Describe the accepted timing without a dependency on the drawing crate.
fn found_message(song: &charter_editor::Song) -> String {
    let timing = song.timing();
    let Some(first) = timing.anchors.first() else {
        return "Timing found".to_owned();
    };
    let bpm = timing
        .bpm_at(first.tick)
        .map_or_else(String::new, |bpm| format!("{bpm} BPM "));
    let seconds = charter_core::ResolvedTime::from(first.seconds).seconds();
    let sign = if seconds < 0.0 { "-" } else { "" };
    let from = format!(
        "{sign}{:02.0}:{:06.3}",
        seconds.abs().div_euclid(60.0),
        seconds.abs().rem_euclid(60.0)
    );
    let sections = match timing.anchors.len() {
        1 => "one section".to_owned(),
        count => format!("{count} sections"),
    };
    format!("Timing found: {bpm}from {from}, {sections}. Ctrl+Z undoes it.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Answer;
    use crate::test_support::PLUGINS;
    use charter_editor::{OpenSong, Song};
    use charter_stepmania::demo;

    #[test]
    fn a_read_only_song_refuses_edits_from_actions_without_changing_its_document() {
        let mut session = Session::new(&[]);
        session.answer(Answer::Opened {
            path: "four.json".into(),
            bytes: demo::song().to_json().unwrap(),
        });
        let before = session.song().unwrap().document().to_json().unwrap();
        for action in [
            Action::Place {
                tick: Tick::new(1920),
                lane: charter_core::LaneIndex::new(0),
                note: crate::Note::Tap,
            },
            Action::SetSection("Verse".to_owned()),
            Action::ToggleBookmark,
            Action::NudgeBpm(1.0),
            Action::SetOffset(Origin::try_from(0.1).unwrap()),
        ] {
            session.update(action);
            assert!(
                session
                    .failure()
                    .is_some_and(|message| message.starts_with("Refused:"))
            );
            assert_eq!(
                session.song().unwrap().document().to_json().unwrap(),
                before
            );
        }
        assert!(!session.song().unwrap().is_modified());
    }

    #[test]
    fn marker_edits_and_tempo_edits_work_without_a_window() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        assert!(session.update(Action::ToggleBookmark).is_none());
        assert!(
            !session
                .song()
                .unwrap()
                .document()
                .document()
                .markers
                .is_empty()
        );
        assert!(session.update(Action::NudgeBpm(1.0)).is_none());
        assert_eq!(
            session
                .song()
                .unwrap()
                .timing()
                .bpm_at(Tick::new(0))
                .unwrap()
                .to_string(),
            "151"
        );
    }

    #[test]
    fn accepted_timing_replaces_the_song_and_rejected_timing_leaves_it() {
        let mut session = Session::new(PLUGINS);
        let file = std::path::PathBuf::from("demo.ogg");
        session.install(OpenSong::new(
            Song::new(demo::song(), PLUGINS),
            None,
            Some(file.clone()),
        ));
        let original = session.song().unwrap().document().document().timing.clone();
        let resolution = session.song().unwrap().document().document().ticks_per_beat;
        let mut found = original.clone();
        found.tempo = charter_core::Bpm::try_from(120.0).unwrap();
        session
            .search
            .start(file.clone(), resolution, crate::Tracker::default());
        session
            .search
            .finish(Ok(found.clone()), Some((&file, resolution)), true);
        session.update(Action::ReviewFoundTiming(false));
        assert_eq!(
            session.song().unwrap().document().document().timing,
            original
        );
        session
            .search
            .start(file.clone(), resolution, crate::Tracker::default());
        session
            .search
            .finish(Ok(found.clone()), Some((&file, resolution)), true);
        session.update(Action::ReviewFoundTiming(true));
        assert_eq!(session.song().unwrap().document().document().timing, found);
    }

    #[test]
    fn refused_timing_edit_carries_its_reason_to_the_view() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        let edit = crate::Edit::Sync {
            tick: Tick::new(0),
            seconds: charter_core::ResolvedTime::from_seconds(1000.0).unwrap(),
        };
        assert!(matches!(
            session.update(Action::Timing(edit)),
            super::super::Outcome::TimingEdited(Some(_))
        ));
    }

    #[test]
    fn timing_questions_issue_host_work_only_on_acceptance() {
        let mut session = Session::default();
        session.search.weights_needed();
        session.update(Action::AnswerWeights(false));
        assert_eq!(session.search.phase(), Finding::Idle);
        assert!(session.take_requests().is_empty());
        session.search.weights_needed();
        let ticket = session.mint_ticket();
        session.timing_ticket = Some(ticket);
        session.update(Action::AnswerWeights(true));
        assert_eq!(session.search.phase(), Finding::Downloading(0.0));
        assert_eq!(
            session.take_requests(),
            [Request::DownloadWeights { ticket }]
        );

        session.search.gpu_missing();
        session.update(Action::AnswerCpu(false));
        assert_eq!(session.search.phase(), Finding::Idle);
        session.search.gpu_missing();
        let cpu_ticket = session.mint_ticket();
        session.timing_ticket = Some(cpu_ticket);
        session.update(Action::AnswerCpu(true));
        assert_eq!(session.search.phase(), Finding::Running(None));
        assert_eq!(
            session.take_requests(),
            [Request::FindTimingOnCpu { ticket: cpu_ticket }]
        );
    }
}
