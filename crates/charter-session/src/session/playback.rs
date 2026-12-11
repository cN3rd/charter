//! Playback position and transport actions.

use super::Session;
use crate::{Request, Sounds};
use charter_audio::Tone;
use charter_audio::playback::{Loaded, PlayedAudio};
use charter_core::{NoteValue, ResolvedTime, Tick, TimeShift};
use charter_editor::Step;
use charter_editor::playback::{Click, Mode, Rate};

impl Session {
    /// Pause and discard analysis for audio no longer used by the open song.
    pub(super) fn forget_stale_audio(&mut self) {
        let wanted = self.audio_file();
        if wanted.as_deref() != self.audio.wanted() {
            let ticket = self.mint_ticket();
            self.audio.select(wanted.clone(), ticket);
            self.request(Request::LoadAudio {
                ticket,
                file: wanted.clone(),
            });
        }
        let reported = self
            .playback
            .audio
            .as_ref()
            .map(|status| status.file.clone());
        if self
            .playback
            .forget_stale(wanted.as_deref(), reported.as_deref())
        {
            self.request(Request::Pause);
        }
    }

    /// Finish a batch of view actions with the transport side effects they caused.
    pub(super) fn finish_frame_transport(&mut self, before: Option<Tick>, pointer_down: bool) {
        if self.playback.is_playing()
            && let Some(song) = self.song()
            && Some(song.cursor()) != before
        {
            self.request(Request::Seek(song.timing().time_at(song.cursor())));
        }
        let Some(played) = self.playback.mix().copied() else {
            return;
        };
        if self.playback.sounds() != Some(&Sounds::of(&self.settings)) {
            if !pointer_down {
                self.replay();
            }
            return;
        }
        let wanted = self.settings.volumes;
        if wanted == played.volumes {
            return;
        }
        if played.mixed_clicks {
            if !pointer_down {
                self.replay();
            }
        } else {
            if wanted.music != played.volumes.music {
                self.request(Request::Volume(wanted.music));
            }
            self.playback.update_mix(PlayedAudio {
                volumes: wanted,
                mixed_clicks: false,
            });
        }
    }

    /// Loop ticks `from..=to`, or pause if that exact loop is already active.
    pub(super) fn toggle_loop(&mut self, from: Tick, to: Tick) {
        if self.playback.mode() == Some(Mode::Loop(from, to)) {
            self.playback.stop();
            self.request(Request::Pause);
        } else if let Some(song) = self.song() {
            self.start(song.timing().time_at(from), Mode::Loop(from, to));
        }
    }

    /// Loaded state for the current song's audio.
    fn loaded(&self) -> Option<&Loaded> {
        let wanted = self.opened()?.editing.audio_file()?;
        self.playback.audio.as_ref()?.for_file(Some(&wanted))
    }

    // ponytail: clicks are scheduled at playback start, not while recording;
    // schedule live if notes added mid-play must sound immediately.
    /// Generate note and metronome tones for the requested audio span.
    fn clicks(&self, until: f64, metronome: bool) -> Vec<(f64, Tone)> {
        let Some(song) = self.song() else {
            return Vec::new();
        };
        let settings = &self.settings;
        let mut grid_clicks = Vec::new();
        if metronome {
            let divisions = if settings.metronome_grid {
                self.timing_grid.unwrap_or(NoteValue::QUARTER)
            } else {
                NoteValue::QUARTER
            };
            let timing = song.timing();
            let resolution = timing.ticks_per_beat();
            if let Some(zero) = ResolvedTime::from_seconds(0.0) {
                'measures: for measure in timing.measures_from(timing.latest_tick_by(zero)) {
                    for (line_tick, kind) in
                        charter_editor::playback::grid_lines(&measure, resolution, divisions)
                    {
                        let at = timing.time_at(line_tick);
                        if at.seconds() > until {
                            break 'measures;
                        }
                        grid_clicks.push((at, kind));
                    }
                }
            }
        }
        let tick = settings.tick_sound.tick();
        charter_editor::playback::clicks(
            song,
            settings.note_ticks,
            settings.tuned_lanes,
            grid_clicks,
            (0.0, until),
        )
        .into_iter()
        .map(|(at, kind)| {
            let tone = match kind {
                Click::Note(cents) => tick.pitched(cents),
                Click::Downbeat => Tone::Accent(settings.metronome_sound),
                Click::Beat => Tone::Beat(settings.metronome_sound),
                Click::Sub => Tone::Sub(settings.metronome_sound),
            };
            (at, tone)
        })
        .collect()
    }

    /// Ask the host to play the current song and mix its click track.
    pub(super) fn start(&mut self, from: ResolvedTime, mode: Mode) {
        let (Some(song), Some(&Loaded::Ready(seconds))) = (self.song(), self.loaded()) else {
            return;
        };
        let from = ResolvedTime::from_seconds(from.seconds().max(0.0)).unwrap_or(from);
        let looping = mode.loop_region(song.timing());
        let until = looping.map_or(seconds, |region| region.end().seconds().min(seconds));
        let clicks = self.clicks(
            until,
            (self.settings.metronome || mode.metronome()) && !self.playback.muted,
        );
        let volumes = self.settings.volumes;
        if self.playback.is_playing() {
            self.request(Request::Pause);
        }
        self.playback.start(
            mode,
            PlayedAudio {
                volumes,
                mixed_clicks: !clicks.is_empty(),
            },
            self.settings.keep_pitch,
            Sounds::of(&self.settings),
        );
        self.request(Request::Play {
            from,
            rate: self.playback.rate().factor(),
            clicks,
            volumes,
            looping,
            keep_pitch: self.settings.keep_pitch,
        });
    }

    /// Restart the playing mode after its sound or rate settings change.
    pub(crate) fn replay(&mut self) {
        if let (Some(song), Some(mode)) = (self.song(), self.playback.mode()) {
            let from = mode.replay_at(song.timing(), song.cursor());
            self.start(from, mode);
        }
    }

    /// Play a short snippet on one side of the cursor.
    pub(super) fn play_snippet(&mut self, side: Step) {
        let Some(song) = self.song() else {
            return;
        };
        if !matches!(self.loaded(), Some(Loaded::Ready(_))) {
            if !self.playback.is_playing() {
                self.report_unavailable_audio();
            }
            return;
        }
        let at = song.timing().time_at(song.cursor());
        let Some(length) = TimeShift::from_seconds(self.settings.snippet_seconds()) else {
            return;
        };
        let (from, until) = match side {
            Step::Earlier => (at - length, at),
            Step::Later => (at, at + length),
        };
        self.start(from, Mode::Snippet { from, until });
    }

    /// Toggle cursor playback, reporting why unavailable audio could not play.
    pub(super) fn toggle_play(&mut self) {
        if self.playback.stop() {
            self.request(Request::Pause);
            return;
        }
        let Some(song) = self.song() else {
            return;
        };
        let from = song.timing().time_at(song.cursor());
        if matches!(self.loaded(), Some(Loaded::Ready(_))) {
            self.start(from, Mode::Cursor);
        } else {
            self.report_unavailable_audio();
        }
    }

    /// Explain why the open song's audio cannot play yet.
    #[expect(
        clippy::non_ascii_literal,
        reason = "the message quotes the audio menu's ellipsis"
    )]
    fn report_unavailable_audio(&mut self) {
        let Some(song) = self.song() else {
            return;
        };
        self.message = match self.loaded() {
            Some(Loaded::Ready(_)) => return,
            Some(Loaded::Failed) => Some(
                "The audio could not be played. Choose another audio file with File > \
                 Choose audio… and try again."
                    .to_owned(),
            ),
            None if self
                .opened()
                .and_then(|open| open.editing.audio_file())
                .is_none() =>
            {
                let name = song.document().document().metadata.audio.as_str();
                Some(match (name == charter_editor::NO_AUDIO, self.no_drops) {
                    (true, false) => "This song has no audio yet: drop an audio file on the \
                        window, or choose one."
                        .to_owned(),
                    (true, true) => "This song has no audio yet: choose one.".to_owned(),
                    (false, false) => format!(
                        "Save the song beside {name}, or drop {name} on the window, to play it."
                    ),
                    (false, true) => format!(
                        "Save the song beside {name}, or choose {name} with File > Choose audio, to play it."
                    ),
                })
            }
            None => Some("The audio is still loading.".to_owned()),
        };
    }

    /// Apply a new playback speed, replaying when pitch lock or mixed clicks require it.
    pub(super) fn set_playback_rate(&mut self, rate: Rate) {
        self.playback.set_rate(rate);
        let Some(mix) = self.playback.mix() else {
            return;
        };
        if self.settings.keep_pitch || self.playback.keep_pitch() == Some(true) || mix.mixed_clicks
        {
            self.replay();
        } else {
            self.request(Request::Rate(rate.factor()));
        }
    }

    /// Advance the audible cursor or end a completed snippet.
    pub(super) fn answer_playhead(&mut self, seconds: f64) {
        let Some(seconds) = ResolvedTime::from_seconds(seconds) else {
            return;
        };
        let Some(mode) = self.playback.mode() else {
            return;
        };
        if matches!(mode, Mode::Snippet { .. }) {
            if mode.snippet_ended(seconds) {
                self.playback.stop();
                self.request(Request::Pause);
            }
            return;
        }
        let rate = self.playback.rate().factor();
        let Some(latency) =
            TimeShift::from_seconds(self.settings.audio_latency_ms.seconds_at(rate))
        else {
            return;
        };
        let Some(input_latency) =
            TimeShift::from_seconds(self.settings.input_latency_ms.seconds_at(rate))
        else {
            return;
        };
        let Some(open) = self.open.as_mut() else {
            return;
        };
        let audible = seconds - latency;
        open.editing
            .song
            .jump_to(open.editing.song.timing().latest_tick_by(audible));
        if let Some(why) = open
            .typing
            .grow(&mut open.editing.song, audible - input_latency, None)
        {
            self.message = Some(why);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Session;
    use super::{PlayedAudio, Sounds};
    use crate::test_support::{PLUGINS, playable};
    use crate::{Action, Answer, Request};
    use charter_core::Tick;
    use charter_editor::playback::Mode;
    use charter_editor::{OpenSong, Song};
    use charter_stepmania::demo;
    use std::path::PathBuf;

    fn start_test_playing(session: &mut Session, mode: Mode) {
        session.playback.start(
            mode,
            PlayedAudio {
                volumes: session.settings.volumes,
                mixed_clicks: false,
            },
            false,
            Sounds::of(&session.settings),
        );
    }

    #[test]
    fn a_non_finite_playhead_does_not_move_the_cursor() {
        let mut session = playable(crate::Settings::default());
        session.update(Action::TogglePlay);
        session.take_requests();
        let before = session.song().unwrap().cursor();
        for seconds in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            session.answer(Answer::Playhead(seconds));
            assert_eq!(session.song().unwrap().cursor(), before);
            assert_eq!(session.take_requests(), []);
        }
    }

    #[test]
    fn playback_plays_at_the_volumes_the_settings_hold() {
        let volumes = charter_audio::Volumes {
            music: charter_audio::Gain::from(0.5),
            ticks: charter_audio::Gain::from(0.25),
            metronome: charter_audio::Gain::from(0.75),
            subdivision: charter_audio::Gain::from(0.5),
        };
        let mut session = playable(crate::Settings {
            volumes,
            ..crate::Settings::default()
        });
        session.update(Action::TogglePlay);
        let requests = session.take_requests();
        let [
            Request::Play {
                volumes: played, ..
            },
        ] = requests.as_slice()
        else {
            panic!("expected play");
        };
        assert_eq!(*played, volumes);
    }

    #[test]
    fn with_no_sounds_chosen_playback_clicks_nothing() {
        let mut session = playable(crate::Settings::default());
        session.update(Action::TogglePlay);
        let requests = session.take_requests();
        let [Request::Play { clicks, .. }] = requests.as_slice() else {
            panic!("expected play");
        };
        assert_eq!(clicks, &[]);
    }

    #[test]
    fn the_metronome_plays_on_every_beat_until_the_audio_ends_accenting_each_measure() {
        use charter_audio::{Kit, Tone};
        let mut session = playable(crate::Settings {
            metronome: true,
            metronome_sound: Kit::PureSine,
            ..crate::Settings::default()
        });
        session.update(Action::TogglePlay);
        let requests = session.take_requests();
        let [Request::Play { clicks, .. }] = requests.as_slice() else {
            panic!("expected play");
        };
        let times: Vec<f64> = clicks.iter().map(|(at, _)| *at).collect();
        assert_eq!(times, [0.0, 0.5, 1.0, 1.5, 2.0]);
        let tones: Vec<Tone> = clicks.iter().map(|(_, tone)| *tone).collect();
        let (accent, beat) = (Tone::Accent(Kit::PureSine), Tone::Beat(Kit::PureSine));
        assert_eq!(tones, [accent, beat, beat, beat, accent]);
    }

    #[test]
    fn empty_and_reversed_tick_loops_play_without_repeating() {
        for (first, last) in [
            (Tick::new(960), Tick::new(960)),
            (Tick::new(960), Tick::new(0)),
        ] {
            let mut session = playable(crate::Settings::default());
            session.update(Action::Loop {
                from: first,
                to: last,
            });
            let requests = session.take_requests();
            let [Request::Play { looping, .. }] = requests.as_slice() else {
                panic!("expected play");
            };
            assert_eq!(*looping, None, "{first:?} to {last:?}");
        }
    }

    #[test]
    fn playback_without_accessible_audio_explains_how_to_supply_it() {
        let mut unsaved = crate::test_support::opened(
            std::path::Path::new("four.json"),
            crate::test_support::four_taps(),
        );
        unsaved.opened_mut().unwrap().editing.path = None;
        unsaved.update(Action::TogglePlay);
        assert!(
            unsaved
                .message()
                .is_some_and(|message| message.contains("Save the song beside a.ogg"))
        );
        assert_eq!(unsaved.take_requests(), []);

        let mut document: serde_json::Value =
            serde_json::from_slice(&crate::test_support::four_taps()).unwrap();
        document["metadata"]["audio"] = serde_json::json!(charter_editor::NO_AUDIO);
        let valid = charter_core::ValidDocument::from_json(&serde_json::to_vec(&document).unwrap())
            .unwrap();
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(valid, PLUGINS), None, None));
        session.update(Action::TogglePlay);
        assert!(
            session
                .message()
                .is_some_and(|message| message.contains("drop an audio file"))
        );
        session = session.without_file_drops();
        session.update(Action::TogglePlay);
        assert!(
            session
                .message()
                .is_some_and(|message| message.contains("choose one"))
        );
        assert!(!session.playback.is_playing());
    }

    #[test]
    fn transport_starts_loaded_audio_with_clicks_and_pauses_on_second_toggle() {
        let mut session = Session::default();
        let file = PathBuf::from("demo.ogg");
        session.install(OpenSong::new(
            Song::new(demo::song(), &[]),
            None,
            Some(file.clone()),
        ));
        crate::test_support::ready_audio(&mut session, file, 60.0);
        session.settings.metronome = true;
        assert!(session.update(Action::TogglePlay).is_none());
        let requests = session.take_requests();
        let [Request::Play { clicks, .. }] = requests.as_slice() else {
            panic!("play must issue a request");
        };
        assert!(clicks.iter().any(|(at, _)| at.abs() < 1e-9));
        assert!(session.update(Action::TogglePlay).is_none());
        assert_eq!(session.take_requests(), [Request::Pause]);
    }

    #[test]
    fn changing_audio_discards_stale_load_state_and_pauses() {
        let mut session = crate::test_support::opened(
            std::path::Path::new("/songs/four.json"),
            crate::test_support::four_taps(),
        );
        let file = PathBuf::from("/songs/a.ogg");
        let ticket = session.mint_ticket();
        session.audio.select(Some(file.clone()), ticket);
        session.answer(Answer::Audio {
            ticket,
            result: crate::AudioJob::Ready { file, seconds: 1.0 },
        });
        start_test_playing(&mut session, Mode::Cursor);
        session
            .song_mut()
            .unwrap()
            .set_audio(charter_core::ResourcePath::new("new.ogg").unwrap())
            .unwrap();
        session.opened_mut().unwrap().editing.audio_file = Some(PathBuf::from("/songs/new.ogg"));
        session.update(Action::CheckAudio);
        assert!(session.playback.audio.is_none());
        assert!(
            matches!(session.take_requests().as_slice(), [Request::LoadAudio { file: Some(path), .. }, Request::Pause] if path == &PathBuf::from("/songs/new.ogg"))
        );
    }

    #[test]
    fn view_grid_divisions_produce_subbeat_clicks_without_egui() {
        let mut session = Session::default();
        let file = PathBuf::from("demo.ogg");
        session.install(OpenSong::new(
            Song::new(demo::song(), &[]),
            None,
            Some(file.clone()),
        ));
        crate::test_support::ready_audio(&mut session, file, 1.0);
        session.settings.metronome_grid = true;
        session.settings.metronome = true;
        assert!(
            session
                .update(Action::SetTimingGrid(
                    charter_core::NoteValue::new(8).unwrap()
                ))
                .is_none()
        );
        assert!(session.update(Action::TogglePlay).is_none());
        let requests = session.take_requests();
        let [Request::Play { clicks, .. }] = requests.as_slice() else {
            panic!("play must issue a request");
        };
        let first_beat = session
            .song()
            .unwrap()
            .timing()
            .time_at(Tick::new(960))
            .seconds();
        assert!(clicks.iter().any(|(at, tone)| {
            *at > 0.0 && *at < first_beat && matches!(tone, charter_audio::Tone::Sub(_))
        }));
    }

    #[test]
    fn hidden_notes_stop_ticking_but_the_metronome_keeps_playing() {
        let mut session = Session::new(PLUGINS);
        session.install(OpenSong::new(Song::new(demo::song(), PLUGINS), None, None));
        session.settings.note_ticks = true;
        let before = session.clicks(30.0, false);
        assert!(!before.is_empty());
        session
            .song_mut()
            .unwrap()
            .set_layer_view(
                charter_editor::LayerIndex::new(0),
                charter_core::LayerView::Hidden,
            )
            .unwrap();
        assert!(session.clicks(30.0, false).is_empty());
        let metronome = session.clicks(1.0, true);
        assert!(!metronome.is_empty());
    }

    #[test]
    fn a_frame_seeks_only_when_its_final_cursor_changed_while_playing() {
        let mut session = Session::default();
        session.install(OpenSong::new(Song::new(demo::song(), &[]), None, None));
        start_test_playing(&mut session, Mode::Cursor);
        let before = session.song().map(Song::cursor);
        session.update(Action::JumpTo(Tick::new(960)));
        session.finish_frame_transport(before, false);
        assert_eq!(
            session.take_requests(),
            [Request::Seek(
                session.song().unwrap().timing().time_at(Tick::new(960))
            )]
        );
    }

    #[test]
    fn live_volume_changes_only_restart_audio_with_mixed_clicks() {
        for metronome in [false, true] {
            let mut session = Session::default();
            let file = PathBuf::from("demo.ogg");
            session.install(OpenSong::new(
                Song::new(demo::song(), &[]),
                None,
                Some(file.clone()),
            ));
            crate::test_support::ready_audio(&mut session, file, 5.0);
            session.settings.metronome = metronome;
            session.update(Action::TogglePlay);
            session.take_requests();
            session.settings.volumes.music = charter_audio::Gain::from(0.3);
            session.finish_frame_transport(session.song().map(Song::cursor), false);
            let requests = session.take_requests();
            if metronome {
                assert!(
                    matches!(
                        requests.as_slice(),
                        [Request::Pause, Request::Play { volumes, .. }]
                        if volumes.music == charter_audio::Gain::from(0.3)
                    ),
                    "{requests:?}"
                );
                session.settings.volumes.metronome = charter_audio::Gain::from(0.2);
                session.finish_frame_transport(session.song().map(Song::cursor), false);
                let metronome_requests = session.take_requests();
                assert!(
                    matches!(
                        metronome_requests.as_slice(),
                        [Request::Pause, Request::Play { volumes, .. }]
                        if volumes.metronome == charter_audio::Gain::from(0.2)
                    ),
                    "{metronome_requests:?}"
                );
            } else {
                assert_eq!(requests, [Request::Volume(charter_audio::Gain::from(0.3))]);
            }
        }
    }

    #[test]
    fn playhead_moves_the_cursor_during_cursor_playback() {
        let mut session = Session::default();
        session.install(OpenSong::new(Song::new(demo::song(), &[]), None, None));
        start_test_playing(&mut session, Mode::Cursor);
        assert!(session.answer(Answer::Playhead(1.0)).is_none());
        assert!(session.song().unwrap().cursor() > Tick::new(0));
        assert!(session.take_requests().is_empty());
    }

    #[test]
    fn a_finished_snippet_pauses_without_moving_the_cursor() {
        let mut session = Session::default();
        session.install(OpenSong::new(Song::new(demo::song(), &[]), None, None));
        let from = charter_core::ResolvedTime::from_seconds(0.0).unwrap();
        let until = charter_core::ResolvedTime::from_seconds(0.5).unwrap();
        start_test_playing(&mut session, Mode::Snippet { from, until });
        assert!(session.answer(Answer::Playhead(1.0)).is_none());
        assert_eq!(session.song().unwrap().cursor(), Tick::new(0));
        assert!(!session.playback.is_playing());
        assert_eq!(session.take_requests(), [Request::Pause]);
    }

    #[test]
    fn playback_rate_changes_use_the_host_rate_when_replay_is_unnecessary() {
        let mut session = Session::default();
        session.settings.keep_pitch = false;
        start_test_playing(&mut session, Mode::Cursor);
        assert!(session.update(Action::SetRate(1.25)).is_none());
        assert_eq!(session.playback.rate().factor(), 1.25);
        assert_eq!(session.take_requests(), [Request::Rate(1.25)]);
    }
}
