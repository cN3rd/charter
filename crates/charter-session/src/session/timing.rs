//! Song timing, markers and automatic timing requests.

use super::Session;
use super::edit::refused;
use crate::{Request, Tracker};
use charter_core::{Origin, Tick};

impl Session {
    /// Continue or decline the offered weights download.
    pub(super) fn answer_weights(&mut self, accept: bool) {
        if let Some(ticket) = self.timing.weights(accept) {
            self.request(Request::DownloadWeights { ticket });
        }
    }

    /// Continue or decline the offered CPU timing search.
    pub(super) fn answer_cpu(&mut self, accept: bool) {
        if let Some(ticket) = self.timing.cpu(accept) {
            self.request(Request::FindTimingOnCpu { ticket });
        }
    }

    /// Apply or discard a timing search result against the song it belongs to.
    pub(super) fn review_found_timing(&mut self, use_it: bool) {
        let open = self.opened().and_then(|open| {
            open.editing
                .audio_file()
                .map(|file| (file, open.editing.song.document().document().ticks_per_beat))
        });
        match self.timing.decide(
            use_it,
            open.as_ref()
                .map(|(file, resolution)| (file.as_path(), *resolution)),
        ) {
            Some(Err(())) => {
                self.message = Some(
                    "The timing found no longer fits the open song, so it was not used".into(),
                );
            }
            Some(Ok(accepted)) => {
                if let Some(song) = self.song_mut() {
                    self.message = Some(match song.replace_timing(accepted) {
                        Ok(()) => found_message(song),
                        Err(refusal) => format!("The timing found was refused: {refusal}"),
                    });
                }
            }
            None => {}
        }
    }

    /// Queue an automatic timing search for the open song's audio.
    pub(super) fn find_timing(&mut self, tracker: Tracker) {
        if self.timing.search().phase() != charter_editor::timing_search::Finding::Idle {
            return;
        }
        let Some((file, ticks_per_beat)) = self.opened().and_then(|open| {
            open.editing
                .audio_file()
                .map(|file| (file, open.editing.song.document().document().ticks_per_beat))
        }) else {
            self.message = Some("Finding the timing needs the song's audio".to_owned());
            return;
        };
        let ticket = self.mint_ticket();
        if self
            .timing
            .begin(ticket, file.clone(), ticks_per_beat, tracker)
        {
            self.request(Request::FindTiming {
                ticket,
                file,
                ticks_per_beat,
                tracker,
            });
        }
    }

    /// Shift the open timing's offset by `by` seconds.
    pub(super) fn nudge_offset(&mut self, by: f64) {
        let Some(song) = self.song_mut() else {
            return;
        };
        let moved = song.timing().time_at(Tick::new(0)).seconds() + by;
        self.message = match Origin::nearest(moved) {
            Ok(offset) => song.set_offset(offset).err().map(refused),
            Err(_) => Some(format!("{moved} s is not an offset")),
        };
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
    let total_ms = (seconds.abs() * 1000.0).round();
    let sign = if seconds < 0.0 && total_ms > 0.0 {
        "-"
    } else {
        ""
    };
    let from = format!(
        "{sign}{:02.0}:{:06.3}",
        total_ms.div_euclid(60_000.0),
        total_ms.rem_euclid(60_000.0) / 1000.0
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
    use crate::test_support::PLUGINS;
    use crate::{Action, Answer, Outcome};
    use charter_editor::timing_search::Finding;
    use charter_editor::{OpenSong, Song};
    use charter_stepmania::demo;

    #[test]
    fn timing_handler_returns_the_edit_result_without_a_later_answer() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        let bpm = charter_core::Bpm::try_from(137.0).unwrap();
        assert!(matches!(
            session.update(Action::Timing(crate::Edit::TailBpm { bpm, merge: false })),
            Some(Outcome::TimingEdited(None))
        ));
        assert_eq!(
            session.song().unwrap().document().document().timing.tempo,
            bpm
        );
        assert!(matches!(
            session.update(Action::Timing(crate::Edit::Sync {
                tick: Tick::new(0),
                seconds: charter_core::ResolvedTime::from_seconds(1000.0).unwrap(),
            })),
            Some(Outcome::TimingEdited(Some(_)))
        ));
        assert!(session.take_requests().is_empty());
    }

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
                    .message()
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
        let next_ticket = session.mint_ticket();
        assert!(
            session
                .timing
                .begin(next_ticket, file.clone(), resolution, Tracker::default())
        );
        session.timing.report(
            next_ticket,
            crate::TimingJob::Found(Ok(found.clone())),
            Some((&file, resolution)),
            true,
        );
        session.update(Action::ReviewFoundTiming(false));
        assert_eq!(
            session.song().unwrap().document().document().timing,
            original
        );
        let ticket = session.mint_ticket();
        assert!(
            session
                .timing
                .begin(ticket, file.clone(), resolution, Tracker::default())
        );
        session.timing.report(
            ticket,
            crate::TimingJob::Found(Ok(found.clone())),
            Some((&file, resolution)),
            true,
        );
        session.update(Action::ReviewFoundTiming(true));
        assert_eq!(session.song().unwrap().document().document().timing, found);
    }

    #[test]
    fn found_message_carries_rounded_milliseconds_into_the_next_minute() {
        for (seconds, expected) in [(59.9999, "01:00.000"), (-59.9999, "-01:00.000")] {
            let mut document = demo::song().document().clone();
            document.timing.anchors = vec![charter_core::Anchor {
                tick: Tick::new(0),
                seconds: Origin::try_from(seconds).unwrap(),
            }];
            let valid = charter_core::ValidDocument::new(document).unwrap();
            let song = Song::new(valid, PLUGINS);
            let message = found_message(&song);
            assert!(message.contains(expected), "{seconds}: {message}");
            assert!(!message.contains("60.000"), "{seconds}: {message}");
        }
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
            Some(Outcome::TimingEdited(Some(_)))
        ));
    }

    #[test]
    fn timing_questions_issue_host_work_only_on_acceptance() {
        let mut session = Session::default();
        let start = |state: &mut Session| {
            let ticket = state.mint_ticket();
            assert!(state.timing.begin(
                ticket,
                std::path::PathBuf::from("a.ogg"),
                charter_core::TicksPerBeat::default(),
                Tracker::default(),
            ));
            ticket
        };
        let declined_ticket = start(&mut session);
        session.timing.report(
            declined_ticket,
            crate::TimingJob::WeightsNeeded,
            None,
            false,
        );
        session.update(Action::AnswerWeights(false));
        assert_eq!(session.search().phase(), Finding::Idle);
        assert!(session.take_requests().is_empty());
        let accepted_ticket = start(&mut session);
        session.timing.report(
            accepted_ticket,
            crate::TimingJob::WeightsNeeded,
            None,
            false,
        );
        session.update(Action::AnswerWeights(true));
        assert_eq!(session.search().phase(), Finding::Downloading(0.0));
        assert!(matches!(
            session.take_requests().as_slice(),
            [Request::DownloadWeights { ticket }] if *ticket == accepted_ticket
        ));

        session
            .timing
            .report(accepted_ticket, crate::TimingJob::GpuMissing, None, false);
        session.update(Action::AnswerCpu(false));
        assert_eq!(session.search().phase(), Finding::Idle);
        let cpu_ticket = start(&mut session);
        session
            .timing
            .report(cpu_ticket, crate::TimingJob::GpuMissing, None, false);
        session.update(Action::AnswerCpu(true));
        assert_eq!(session.search().phase(), Finding::Running(None));
        assert_eq!(
            session.take_requests(),
            [Request::FindTimingOnCpu { ticket: cpu_ticket }]
        );
    }

    #[test]
    fn refused_retry_while_old_worker_stops_releases_the_attempted_search() {
        let mut session = crate::test_support::opened(
            std::path::Path::new("/songs/four.json"),
            crate::test_support::four_taps(),
        );
        session.update(Action::FindTiming(Tracker::BeatThis));
        let first = session.timing_ticket().unwrap();
        session.update(Action::CancelTiming);
        session.update(Action::FindTiming(Tracker::Mapperatorinator));
        let refused = session.timing_ticket().unwrap();
        assert_ne!(first, refused);
        session.answer(Answer::Timing {
            ticket: refused,
            result: crate::TimingJob::Refused {
                why: "another worker is stopping".to_owned(),
            },
        });
        assert_eq!(session.search().phase(), Finding::Idle);
        assert!(session.timing_ticket().is_none());
        session.update(Action::FindTiming(Tracker::BeatThis));
        let retry = session.timing_ticket().unwrap();
        assert_ne!(retry, refused);
        session.answer(Answer::Timing {
            ticket: first,
            result: crate::TimingJob::Refused {
                why: "stale".to_owned(),
            },
        });
        assert_eq!(session.timing_ticket(), Some(retry));
        assert_eq!(session.search().phase(), Finding::Running(None));
    }
}
