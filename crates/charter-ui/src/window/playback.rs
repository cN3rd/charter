//! Playback and audio-rate state changes.

use super::{Loaded, Tick, Window, latency};
use charter_editor::playback::AudioState;

impl Window {
    /// Click track used by the latency calibration window.
    pub(super) fn calibration_beat(session: &super::Session) -> latency::Beat {
        let Some(song) = session.song() else {
            return latency::Beat::default();
        };
        let timing = song.timing();
        let first = timing
            .anchors
            .first()
            .map_or(Tick::new(0), |anchor| anchor.tick);
        let per_measure = timing
            .measures_from(first)
            .next()
            .map_or(4, |measure| measure.meter.numerator.get());
        latency::Beat::of(timing.tempo_at(first).bpm(), per_measure)
    }
    /// User-facing audio load or timing-discovery status.
    pub(super) fn audio_state(&self, session: &super::Session) -> String {
        if let crate::settings::FfmpegStatus::Downloading(share) = &self.ffmpeg_status {
            return format!("Downloading ffmpeg, {:.0}%", share * 100.0);
        }
        let audio = match (session.audio_file(), Self::loaded(session)) {
            (None, _) => AudioState::Missing,
            (Some(_), Some(Loaded::Ready(_))) => AudioState::Ready,
            (Some(_), Some(Loaded::Failed)) => AudioState::Failed,
            (Some(_), None) => AudioState::Loading,
        };
        charter_editor::playback::audio_state(session.search(), audio)
    }
    /// Loaded state for the currently selected audio file.
    pub(super) fn loaded(session: &super::Session) -> Option<&Loaded> {
        let wanted = session
            .opened()
            .and_then(|open| open.editing.audio_file())?;
        session.playback().audio.as_ref()?.for_file(Some(&wanted))
    }
}

#[cfg(test)]
mod tests {
    use crate::window::test_support::*;

    #[test]
    fn the_settings_window_shows_one_page_at_a_time_starting_with_editing() {
        let mut harness = editable_demo();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        assert!(
            harness
                .query_by_role_and_label(Role::CheckBox, "Move on a snap after placing a note")
                .is_some()
        );
        assert!(
            harness
                .query_by_role_and_label(Role::ComboBox, "Notefield")
                .is_none()
        );
        settings_page(&mut harness, "Display");
        assert!(
            harness
                .query_by_role_and_label(Role::CheckBox, "Move on a snap after placing a note")
                .is_none()
        );
        assert!(
            harness
                .query_by_role_and_label(Role::ComboBox, "Notefield")
                .is_some()
        );
    }
    #[test]
    fn restore_defaults_puts_every_setting_back_but_the_calibration_and_recent_songs() {
        let mut app = Editor::new(PLUGINS).with_settings(Settings {
            metronome: true,
            tuned_lanes: true,
            zoom: 150.0.into(),
            input_latency_ms: 25.0.into(),
            ..Settings::default()
        });
        app.answer(Answer::Opened {
            path: (Path::new("/songs/four.json")).to_path_buf(),
            bytes: four_taps(),
        });
        let mut harness = window(app);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        harness.get_by_label("Restore defaults").click();
        harness.run();
        harness
            .query_all_by_label("Restore defaults")
            .last()
            .unwrap()
            .click();
        harness.run();
        let calibrated = Settings {
            input_latency_ms: 25.0.into(),
            recent: vec![PathBuf::from("/songs/four.json")],
            ..Settings::default()
        };
        assert_eq!(harness.state().settings(), &calibrated);
    }
    #[test]
    fn the_settings_window_turns_the_notefield_and_picks_sounds() {
        let mut harness = editable_demo();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        settings_page(&mut harness, "Display");
        harness
            .get_by_role_and_label(Role::ComboBox, "Notefield")
            .click();
        harness.run();
        harness
            .get_by_label("Horizontal, notes travel left")
            .click();
        harness.run();
        assert_eq!(harness.state().settings().direction, Direction::Left);
        settings_page(&mut harness, "Sounds");
        harness
            .get_by_role_and_label(Role::CheckBox, "Metronome")
            .click();
        harness.run();
        harness
            .get_by_role_and_label(Role::ComboBox, "Metronome sound")
            .scroll_to_me();
        harness.run();
        harness
            .get_by_role_and_label(Role::ComboBox, "Metronome sound")
            .click();
        harness.run();
        harness.get_by_label("Shaker burst").click();
        harness.run();
        assert!(harness.state().settings().metronome);
        assert_eq!(harness.state().settings().metronome_sound, Kit::ShakerBurst);
        harness.get_by_label("Preview the metronome").click();
        harness.run();
        let preview = harness.state_mut().take_requests();
        let Some(Request::Preview { clicks, .. }) = preview.last() else {
            panic!("expected a preview, got {preview:?}");
        };
        let tones: Vec<Tone> = clicks.iter().map(|(_, tone)| *tone).collect();
        let (accent, beat) = (Tone::Accent(Kit::ShakerBurst), Tone::Beat(Kit::ShakerBurst));
        assert_eq!(tones, [accent, beat, beat, beat]);
        assert!(
            harness
                .query_by_role_and_label(Role::ComboBox, "Note tick sound")
                .is_some()
        );
    }
    #[test]
    fn play_after_an_audio_load_failure_explains_how_to_try_again() {
        let mut harness = four_taps_at("/songs/four.json");
        harness.state_mut().answer_audio(AudioJob::Failed {
            file: (Path::new("/songs/a.ogg")).to_path_buf(),
            why: ("unsupported codec").to_owned(),
        });
        harness.run();
        harness.get_by_label("Dismiss").click();
        harness.run();
        space(&mut harness);
        assert!(
            harness
                .query_by_label_contains("Choose another audio file")
                .is_some()
        );
        assert_eq!(harness.state_mut().take_requests(), []);
    }
    #[test]
    fn space_plays_from_the_cursor_and_pauses() {
        let mut harness = playable();
        harness.key_press(egui::Key::ArrowDown);
        harness.run();
        space(&mut harness);
        let Request::Play { from, rate, .. } = request(&mut harness) else {
            panic!("expected play");
        };
        assert_eq!(from, ResolvedTime::from_seconds(0.125).unwrap());
        assert!((rate - 1.0).abs() < f64::EPSILON);
        space(&mut harness);
        assert_eq!(request(&mut harness), Request::Pause);
    }
    #[test]
    fn audio_that_failed_to_load_says_why_and_does_not_play() {
        let mut harness = four_taps_at("/songs/four.json");
        harness.state_mut().answer_audio(AudioJob::Failed {
            file: (Path::new("/songs/a.ogg")).to_path_buf(),
            why: ("no such file").to_owned(),
        });
        harness.run();
        assert!(harness.query_by_label_contains("no such file").is_some());
        space(&mut harness);
        assert_eq!(harness.state_mut().take_requests(), []);
    }
    #[test]
    fn the_cursor_follows_the_playhead() {
        let mut harness = playable();
        space(&mut harness);
        harness.state_mut().take_requests();
        harness.state_mut().answer(Answer::Playhead(0.5));
        harness.run();
        assert!(cursor_shows(&harness, "0:1:0"));
        assert_eq!(harness.state_mut().take_requests(), []);
    }
    #[test]
    fn a_lane_key_while_playing_places_the_input_latency_before_the_cursor() {
        let mut harness = playable_with(Settings {
            input_latency_ms: 250.0.into(),
            ..Settings::default()
        });
        space(&mut harness);
        harness.state_mut().take_requests();
        // Heard at 0.88 s, meant at 0.63 s: tick 1209, the nearest sixteenth 1200.
        harness.state_mut().answer(Answer::Playhead(0.88));
        harness.run();
        harness.key_press(egui::Key::Num1);
        harness.run();
        assert_eq!(lanes_at(&harness, 1200), [0]);
    }
    #[test]
    fn a_lane_key_held_while_playing_grows_a_hold_until_it_comes_up() {
        let mut harness = playable();
        space(&mut harness);
        play_to(&mut harness, 0.5);
        harness.key_down(egui::Key::Num1);
        harness.run();
        play_to(&mut harness, 0.6);
        assert_eq!(note_at(&harness, 960, 0), Some(tap()));
        play_to(&mut harness, 0.9);
        assert_eq!(note_at(&harness, 960, 0), Some(hold(720)));
        play_to(&mut harness, 1.13);
        harness.key_up(egui::Key::Num1);
        harness.run();
        play_to(&mut harness, 1.6);
        assert_eq!(note_at(&harness, 960, 0), Some(hold(1200)));
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        assert_eq!(note_at(&harness, 960, 0), None);
    }
    #[test]
    fn a_chord_held_while_playing_undoes_in_one_step() {
        let mut harness = playable();
        space(&mut harness);
        play_to(&mut harness, 0.5);
        harness.key_down(egui::Key::Num1);
        harness.key_down(egui::Key::Num2);
        harness.run();
        for seconds in [0.75, 0.9, 1.1] {
            play_to(&mut harness, seconds);
        }
        harness.key_up(egui::Key::Num1);
        harness.key_up(egui::Key::Num2);
        harness.run();
        assert!(note_at(&harness, 960, 0).is_some_and(|note| note["kind"] == "hold"));
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        assert_eq!(note_at(&harness, 960, 0), None);
        assert_eq!(note_at(&harness, 960, 1), None);
    }
    #[test]
    fn a_lane_key_let_go_quickly_while_playing_stays_a_tap() {
        let mut harness = playable();
        space(&mut harness);
        play_to(&mut harness, 0.5);
        harness.key_down(egui::Key::Num1);
        harness.run();
        play_to(&mut harness, 0.62);
        harness.key_up(egui::Key::Num1);
        harness.run();
        play_to(&mut harness, 1.0);
        assert_eq!(note_at(&harness, 960, 0), Some(tap()));
    }
    #[test]
    fn moving_the_cursor_while_playing_seeks_there() {
        let mut harness = playable();
        space(&mut harness);
        harness.state_mut().take_requests();
        harness.key_press(egui::Key::PageDown);
        harness.run();
        let Request::Seek(to) = request(&mut harness) else {
            panic!("expected a seek");
        };
        assert_eq!(to, ResolvedTime::from_seconds(2.0).unwrap());
    }
    #[test]
    fn audio_under_clicks_plays_again_at_a_new_speed_even_letting_its_pitch_follow() {
        let mut harness = playable_with(Settings {
            keep_pitch: false,
            metronome: true,
            ..Settings::default()
        });
        space(&mut harness);
        let Request::Play { clicks, .. } = request(&mut harness) else {
            panic!("expected playback");
        };
        assert!(!clicks.is_empty());
        harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowLeft);
        harness.run();
        let requests = harness.state_mut().take_requests();
        let Some(Request::Play { rate, .. }) = requests.last() else {
            panic!("expected playback again, got {requests:?}");
        };
        assert!((rate - 0.9).abs() < 1e-9, "{rate}");
    }
    #[test]
    fn q_plays_the_snippet_before_the_cursor_and_stops_there_leaving_it_in_place() {
        let mut harness = playable();
        harness.key_press(egui::Key::PageDown);
        harness.run();
        harness.state_mut().take_requests();
        harness.key_press(egui::Key::Q);
        harness.run();
        let Request::Play { from, looping, .. } = request(&mut harness) else {
            panic!("expected play");
        };
        assert!((from.seconds() - 1.8).abs() < 1e-9, "{from:?}");
        assert_eq!(looping, None);
        harness.state_mut().answer(Answer::Playhead(1.9));
        harness.run();
        assert_eq!(harness.state_mut().take_requests(), []);
        assert!(cursor_shows(&harness, "1:0:0"));
        harness.state_mut().answer(Answer::Playhead(2.01));
        harness.run();
        assert_eq!(request(&mut harness), Request::Pause);
        assert!(cursor_shows(&harness, "1:0:0"));
        harness.key_press(egui::Key::Q);
        harness.run();
        assert!(
            matches!(request(&mut harness), Request::Play { from: again, .. } if (again.seconds() - 1.8).abs() < 1e-9)
        );
    }

    #[test]
    fn a_snippet_before_the_audio_starts_at_zero_and_keeps_its_end() {
        let mut harness = playable();
        harness.key_press(egui::Key::Q);
        harness.run();
        let Request::Play { from, .. } = request(&mut harness) else {
            panic!("expected play");
        };
        assert_eq!(from, ResolvedTime::from_seconds(0.0).unwrap());
        harness.state_mut().answer(Answer::Playhead(0.0));
        assert_eq!(request(&mut harness), Request::Pause);
    }
    #[test]
    fn w_plays_the_snippet_after_the_cursor_and_stops_at_its_end() {
        let mut harness = playable();
        harness.key_press(egui::Key::PageDown);
        harness.run();
        harness.state_mut().take_requests();
        harness.key_press(egui::Key::W);
        harness.run();
        let Request::Play { from, .. } = request(&mut harness) else {
            panic!("expected play");
        };
        assert!((from.seconds() - 2.0).abs() < 1e-9, "{from:?}");
        harness.state_mut().answer(Answer::Playhead(2.1));
        harness.run();
        assert_eq!(harness.state_mut().take_requests(), []);
        assert!(cursor_shows(&harness, "1:0:0"));
        harness.state_mut().answer(Answer::Playhead(2.2));
        harness.run();
        assert_eq!(request(&mut harness), Request::Pause);
        space(&mut harness);
        assert!(
            matches!(request(&mut harness), Request::Play { from: again, .. } if (again.seconds() - 2.0).abs() < 1e-9)
        );
    }
    #[test]
    fn a_non_finite_playhead_does_not_end_a_snippet() {
        let mut harness = playable();
        harness.key_press(egui::Key::PageDown);
        harness.run();
        harness.state_mut().take_requests();
        harness.key_press(egui::Key::W);
        harness.run();
        harness.state_mut().take_requests();
        harness.state_mut().answer(Answer::Playhead(f64::INFINITY));
        assert_eq!(harness.state_mut().take_requests(), []);
        harness.state_mut().answer(Answer::Playhead(2.2));
        assert_eq!(request(&mut harness), Request::Pause);
    }
    #[test]
    fn the_snippet_plays_as_long_as_the_settings_say() {
        let mut harness = playable_with(Settings {
            snippet_ms: 400_u32.into(),
            ..Settings::default()
        });
        harness.key_press(egui::Key::PageDown);
        harness.run();
        harness.state_mut().take_requests();
        harness.key_press(egui::Key::Q);
        harness.run();
        let Request::Play { from, .. } = request(&mut harness) else {
            panic!("expected play");
        };
        assert!((from.seconds() - 1.6).abs() < 1e-9, "{from:?}");
    }
    #[test]
    fn space_during_a_snippet_pauses_it_and_then_plays_on_normally() {
        let mut harness = playable();
        harness.key_press(egui::Key::W);
        harness.run();
        harness.state_mut().take_requests();
        space(&mut harness);
        assert_eq!(request(&mut harness), Request::Pause);
        space(&mut harness);
        harness.state_mut().take_requests();
        harness.state_mut().answer(Answer::Playhead(1.0));
        harness.run();
        assert_eq!(harness.state_mut().take_requests(), []);
        assert!(cursor_shows(&harness, "0:2:0"));
    }
    #[test]
    fn playback_that_ends_stops() {
        let mut harness = playable();
        space(&mut harness);
        harness.state_mut().take_requests();
        harness.state_mut().answer(Answer::PlaybackEnded);
        harness.run();
        space(&mut harness);
        assert!(matches!(request(&mut harness), Request::Play { .. }));
    }
    #[test]
    fn shift_left_and_right_change_the_playback_rate_without_touching_the_chart() {
        let mut harness = playable_with(Settings {
            keep_pitch: false,
            ..Settings::default()
        });
        let before = harness.state().song().unwrap().document().clone();
        space(&mut harness);
        harness.state_mut().take_requests();
        harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowLeft);
        harness.run();
        let Request::Rate(rate) = request(&mut harness) else {
            panic!("expected a rate");
        };
        assert!((rate - 0.9).abs() < 1e-9, "{rate}");
        assert!(harness.query_by_label("Speed 90%").is_some());
        let command = egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT);
        harness.key_press_modifiers(command, egui::Key::ArrowRight);
        harness.run();
        let Request::Rate(requested_rate) = request(&mut harness) else {
            panic!("expected a rate");
        };
        assert!((requested_rate - 0.91).abs() < 1e-9, "{requested_rate}");
        let after = harness.state().song().unwrap().document();
        assert_eq!(after.document(), before.document());
    }
    #[test]
    fn audio_keeping_its_pitch_plays_again_at_a_new_speed() {
        let mut harness = playable();
        space(&mut harness);
        let Request::Play { keep_pitch, .. } = request(&mut harness) else {
            panic!("expected playback");
        };
        assert!(keep_pitch);
        harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowLeft);
        harness.run();
        let requests = harness.state_mut().take_requests();
        let Some(Request::Play { rate, .. }) = requests.last() else {
            panic!("expected playback again, got {requests:?}");
        };
        assert!((rate - 0.9).abs() < 1e-9, "{rate}");
    }
    #[test]
    fn changing_the_sounds_in_the_settings_while_playing_plays_again_with_them() {
        let mut harness = playable_with(Settings {
            note_ticks: true,
            ..Settings::default()
        });
        space(&mut harness);
        harness.state_mut().take_requests();
        harness.state_mut().apply(Action::ToggleTunedLanes);
        harness.run();
        let requests = harness.state_mut().take_requests();
        let Some(Request::Play { clicks, .. }) = requests.last() else {
            panic!("expected playback again, got {requests:?}");
        };
        assert!(
            clicks
                .iter()
                .any(|(_, tone)| *tone != charter_audio::Tick::Click.tone())
        );
        harness.run();
        assert_eq!(harness.state_mut().take_requests(), [], "once");
    }
    #[test]
    fn turning_keep_pitch_off_while_playing_plays_again_and_speeds_follow() {
        let mut harness = playable();
        harness.state_mut().apply(Action::SetRate(0.6));
        space(&mut harness);
        harness.state_mut().take_requests();
        let mut settings = harness.state().settings().clone();
        settings.keep_pitch = false;
        harness
            .state_mut()
            .apply(Action::ReplaceSettings(Box::new(settings)));
        harness.run();
        let requests = harness.state_mut().take_requests();
        assert!(
            matches!(
                requests.last(),
                Some(Request::Play {
                    keep_pitch: false,
                    ..
                })
            ),
            "{requests:?}"
        );
        harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowRight);
        harness.run();
        let Request::Rate(rate) = request(&mut harness) else {
            panic!("expected a rate");
        };
        assert!((rate - 0.7).abs() < 1e-9, "{rate}");
    }
    #[test]
    fn the_playback_rate_stays_between_a_tenth_and_four_times() {
        let mut harness = playable();
        for _ in 0..40 {
            harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowLeft);
        }
        harness.run();
        assert!(harness.query_by_label("Speed 10%").is_some());
        space(&mut harness);
        let Request::Play { rate, .. } = request(&mut harness) else {
            panic!("expected play");
        };
        assert!((rate - 0.1).abs() < 1e-9, "{rate}");
    }
    #[test]
    fn the_toolbar_and_the_sounds_page_both_set_the_volumes() {
        let mut harness = playable_with(Settings::default());
        harness.get_by_label("Volume").click();
        harness.run();
        assert!(
            harness
                .query_by_role_and_label(Role::Slider, "Music volume")
                .is_some()
        );
        harness.key_press(egui::Key::Escape);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
        harness.run();
        settings_page(&mut harness, "Sounds");
        for name in ["Music volume", "Note tick volume", "Metronome volume"] {
            assert!(
                harness
                    .query_by_role_and_label(Role::Slider, name)
                    .is_some(),
                "{name}"
            );
        }
    }
    #[test]
    fn shift_f4_tunes_the_note_ticks_by_lane() {
        let mut harness = playable_with(Settings {
            note_ticks: true,
            tick_sound: Sound::Clap,
            ..Settings::default()
        });
        harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::F4);
        harness.run();
        assert!(harness.state().settings().tuned_lanes);
        let clicks = clicks_played(&mut harness);
        let tones: Vec<_> = clicks.iter().map(|(_, tone)| *tone).collect();
        let clap = |cents| charter_audio::Tick::Clap.pitched(cents);
        assert_eq!(tones, [clap(-300), clap(-100), clap(100), clap(300)]);
        space(&mut harness);
        harness.get_by_label("Tuned lanes").click();
        harness.run();
        assert!(!harness.state().settings().tuned_lanes);
    }
    #[test]
    fn the_tick_sound_plays_on_every_note_even_before_the_cursor() {
        let mut harness = playable_with(Settings {
            note_ticks: true,
            tick_sound: Sound::Beep,
            ..Settings::default()
        });
        harness.key_press(egui::Key::ArrowDown);
        harness.run();
        let clicks = clicks_played(&mut harness);
        let times: Vec<f64> = clicks.iter().map(|(at, _)| *at).collect();
        assert_eq!(times, [0.0, 0.125, 0.25, 0.375]);
        assert!(
            clicks
                .iter()
                .all(|(_, tone)| *tone == charter_audio::Tick::Beep.tone())
        );
    }
    #[test]
    fn l_loops_the_bar_under_the_cursor_with_the_metronome() {
        let mut harness = listening(Settings::default());
        harness.key_press(egui::Key::L);
        harness.run();
        let (from, looping, clicks) = played(&mut harness);
        assert!(from.abs() < 1e-9);
        assert_eq!(looping, Some((0.0, 2.0)));
        assert!(
            clicks
                .iter()
                .any(|(_, tone)| matches!(tone, Tone::Accent(_)))
        );
        harness.key_press(egui::Key::L);
        harness.run();
        assert_eq!(harness.state_mut().take_requests(), [Request::Pause]);
    }
    #[test]
    fn r_switches_to_the_alternate_speed_and_back() {
        let mut harness = listening(Settings::default());
        harness.key_press(egui::Key::R);
        harness.run();
        assert!((harness.state().session.playback().rate().factor() - 0.6).abs() < 1e-9);
        harness.key_press(egui::Key::R);
        harness.run();
        assert!((harness.state().session.playback().rate().factor() - 1.0).abs() < 1e-9);
    }
    #[test]
    fn a_metronome_following_the_grid_clicks_between_beats_too() {
        let mut harness = listening(Settings {
            metronome: true,
            metronome_grid: true,
            ..Settings::default()
        });
        harness.key_press(egui::Key::Num6);
        harness.run();
        space(&mut harness);
        let (_, _, clicks) = played(&mut harness);
        let subs = clicks
            .iter()
            .filter(|(_, tone)| matches!(tone, Tone::Sub(_)))
            .count();
        let beats = clicks
            .iter()
            .filter(|(_, tone)| matches!(tone, Tone::Beat(_)))
            .count();
        assert_eq!((beats, subs), (3, 4), "{clicks:?}");
    }
    #[test]
    fn c_toggles_the_metronome_and_shift_c_mutes_it_while_held() {
        let mut harness = listening(Settings {
            metronome: true,
            ..Settings::default()
        });
        space(&mut harness);
        played(&mut harness);
        harness.event(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
        harness.key_down_modifiers(egui::Modifiers::SHIFT, egui::Key::C);
        harness.run();
        let (_, _, muted) = played(&mut harness);
        assert!(muted.is_empty(), "{muted:?}");
        harness.key_up_modifiers(egui::Modifiers::SHIFT, egui::Key::C);
        harness.run();
        let (_, _, back) = played(&mut harness);
        assert!(!back.is_empty());
        harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        harness.key_press(egui::Key::C);
        harness.run();
        assert!(!harness.state().settings().metronome);
    }
    #[test]
    fn the_cursor_shows_what_is_heard_by_the_calibrated_latency() {
        let mut harness = playable_with(Settings {
            audio_latency_ms: 250.0.into(),
            ..Settings::default()
        });
        space(&mut harness);
        harness.state_mut().take_requests();
        harness.state_mut().answer(Answer::Playhead(0.75));
        harness.run();
        assert!(cursor_shows(&harness, "0:1:0"));
    }
    #[test]
    fn the_cursor_scales_calibrated_latency_to_slowed_audio_time() {
        let mut harness = playable_with(Settings {
            audio_latency_ms: 250.0.into(),
            ..Settings::default()
        });
        harness.state_mut().apply(Action::SetRate(0.5));
        space(&mut harness);
        let Request::Play { rate, .. } = request(&mut harness) else {
            panic!("expected playback");
        };
        assert!((rate - 0.5).abs() < f64::EPSILON);

        harness.state_mut().answer(Answer::Playhead(0.75));
        harness.run();
        assert_eq!(harness.state().song().unwrap().cursor(), Tick::new(1200));
    }
    #[test]
    fn f3_and_f4_turn_the_metronome_and_the_note_ticks_on_and_off() {
        let mut harness = editable_demo();
        harness.key_press(egui::Key::F3);
        harness.key_press(egui::Key::F4);
        harness.run();
        let settings = harness.state().settings();
        assert_eq!((settings.metronome, settings.note_ticks), (true, true));
        harness.key_press(egui::Key::F3);
        harness.run();
        assert!(!harness.state().settings().metronome);
    }
    #[test]
    fn audio_that_moves_under_the_song_stops_playing_until_it_loads_again() {
        let mut harness = playable();
        space(&mut harness);
        harness.state_mut().take_requests();
        harness.state_mut().apply(Action::SaveAs);
        assert!(
            harness
                .state_mut()
                .take_requests()
                .iter()
                .any(|request| matches!(request, Request::SaveAs { .. }))
        );
        harness
            .state_mut()
            .answer(Answer::Saved(Saved::To(PathBuf::from(
                "/elsewhere/four.json",
            ))));
        harness.run();
        harness.state_mut().take_requests();
        space(&mut harness);
        assert_eq!(harness.state_mut().take_requests(), []);
        assert!(harness.query_by_label_contains("still loading").is_some());
    }
    #[test]
    fn opening_another_song_while_playing_pauses_first() {
        let mut harness = playable();
        space(&mut harness);
        harness.state_mut().take_requests();
        harness.state_mut().apply(Action::OpenDemo);
        harness.run();
        assert_eq!(
            harness.state_mut().take_requests(),
            [Request::DropAutosave, Request::Pause]
        );
        assert!(!harness.state().is_playing());
    }
    #[test]
    fn saving_while_playing_saves_and_keeps_playing() {
        let mut harness = playable();
        space(&mut harness);
        harness.state_mut().take_requests();
        harness.key_press(egui::Key::Num1);
        harness.run();
        harness.state_mut().take_requests();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
        harness.run();
        assert!(matches!(request(&mut harness), Request::Write { .. }));
        assert!(harness.state().is_playing());
    }
    #[test]
    #[expect(
        clippy::non_ascii_literal,
        reason = "the test clicks the Open song button with its ellipsis"
    )]
    fn the_empty_window_opens_a_song_from_a_file() {
        let mut harness = window(Editor::new(GAMES));
        harness.get_by_label("Open song…").click();
        harness.run();
        assert_eq!(request(&mut harness), Request::Open);
    }
    #[test]
    fn a_song_whose_audio_cannot_be_found_says_how_to_play_it() {
        let mut harness = editable_demo();
        space(&mut harness);
        assert!(
            harness
                .query_by_label_contains("drop demo.ogg on the window")
                .is_some()
        );
    }
    #[test]
    #[expect(
        clippy::non_ascii_literal,
        reason = "the test clicks the Choose audio button with its ellipsis"
    )]
    fn a_new_song_asks_the_host_to_choose_its_audio() {
        let mut harness = created();
        harness.get_by_label("Choose audio…").click();
        harness.run();
        assert_eq!(request(&mut harness), Request::ChooseAudio);
        harness.state_mut().answer(Answer::UsedAudio {
            file: (Path::new("/music/track.ogg")).to_path_buf(),
        });
        harness.run();
        assert_eq!(audio(&harness), "track.ogg");
        assert!(!no_audio(&harness));
    }
    #[test]
    fn the_status_bar_says_how_the_audio_stands() {
        let harness = created();
        assert!(harness.query_by_label("No audio").is_some());
        let loading_harness = four_taps_at("/songs/four.json");
        assert!(loading_harness.query_by_label("Audio loading").is_some());
        let mut ready_harness = playable();
        assert!(ready_harness.query_by_label("Audio ready").is_some());
        space(&mut ready_harness);
        assert!(ready_harness.query_by_label("Playing").is_some());
    }
    #[test]
    #[expect(
        clippy::non_ascii_literal,
        reason = "the test clicks the New song menu label with its ellipsis"
    )]
    fn the_file_menu_and_ctrl_n_start_a_new_song_and_cancel_leaves_it() {
        let mut harness = window(Editor::new(GAMES));
        harness.get_by_label("File").click();
        harness.run();
        // The menu's item, named with its shortcut, rather than the welcome screen's.
        harness.get_by_label("New song… Ctrl+N").click();
        harness.run();
        assert!(dialog_open(&harness));
        harness.get_by_label("Cancel").click();
        harness.run();
        assert!(!dialog_open(&harness));
        assert!(harness.state().session.opened().is_none());
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
        harness.run();
        assert!(dialog_open(&harness));
    }
    #[test]
    #[expect(
        clippy::non_ascii_literal,
        reason = "the test clicks the Choose audio button with its ellipsis"
    )]
    fn the_new_song_dialog_chooses_its_audio_through_the_host() {
        let mut harness = new_song_dialog();
        harness.get_by_label("Choose audio…").click();
        harness.run();
        assert_eq!(request(&mut harness), Request::ChooseAudio);
        harness.state_mut().answer(Answer::UsedAudio {
            file: (Path::new("/music/picked.flac")).to_path_buf(),
        });
        harness.run();
        assert!(harness.query_by_label("picked.flac").is_some());
        assert!(matches!(request(&mut harness), Request::ReadTags { .. }));
    }
    #[test]
    fn tags_for_audio_the_song_no_longer_plays_are_ignored() {
        let mut harness = editable_four_taps();
        drop_file(&mut harness, "/music/track.ogg");
        read_tags(&mut harness, "/music/other.ogg", "Starlight", "The Lanes");
        assert!(harness.query_by_label_contains(OFFER).is_none());
        assert_eq!(facts(&harness), ("Four".to_owned(), "a".to_owned()));
    }
    #[test]
    fn a_loop_restarts_from_its_beginning_when_its_sound_changes() {
        let mut harness = listening(Settings {
            note_ticks: true,
            ..Settings::default()
        });
        harness.key_press(egui::Key::L);
        harness.run();
        played(&mut harness);
        harness.state_mut().answer(Answer::Playhead(1.0));
        harness.state_mut().apply(Action::ToggleTunedLanes);
        harness.run();
        let requests = harness.state_mut().take_requests();
        assert!(
            requests
                .iter()
                .any(|request| matches!(request, Request::Pause))
        );
        let Some(Request::Play {
            from,
            looping,
            clicks,
            ..
        }) = requests.last()
        else {
            panic!("expected restarted loop: {requests:?}");
        };
        assert!(from.seconds().abs() < 1e-9);
        assert_eq!(
            *looping,
            LoopRegion::new(
                ResolvedTime::from_seconds(0.0).unwrap(),
                ResolvedTime::from_seconds(2.0).unwrap()
            )
        );
        assert!(
            clicks
                .iter()
                .any(|(_, tone)| *tone != charter_audio::Tick::Click.tone())
        );
        harness.run();
        assert_eq!(harness.state_mut().take_requests(), []);
    }
    #[test]
    fn a_paused_loop_stays_paused_through_a_timing_edit() {
        let mut harness = listening(Settings::default());
        harness.key_press(egui::Key::L);
        harness.run();
        harness.state_mut().apply(Action::TogglePlay);
        harness.state_mut().take_requests();
        let bpm = charter_document::Bpm::try_from(100.0).unwrap();
        let edit = charter_session::Edit::SetBpmAt {
            tick: Tick::new(0),
            bpm,
        };
        harness.state_mut().apply(Action::Timing(edit));
        harness.run();
        assert_eq!(bpm_at_cursor(&harness), Some((0, "100".to_owned())));
        assert_eq!(harness.state_mut().take_requests(), []);
        assert!(!harness.state().is_playing());
    }
    #[test]
    fn a_volume_change_under_a_loops_clicks_keeps_it_looping() {
        let mut harness = listening(Settings::default());
        harness.key_press(egui::Key::L);
        harness.run();
        played(&mut harness);
        let mut volumes = harness.state().settings().volumes;
        volumes.music = Gain::from(0.3);
        harness.state_mut().apply(Action::SetVolumes(volumes));
        harness.run();
        let (from, looping, _) = played(&mut harness);
        assert!(from.abs() < 1e-9, "{from}");
        assert_eq!(looping, Some((0.0, 2.0)));
    }
    #[test]
    fn a_sound_change_during_a_snippet_plays_the_snippet_again() {
        let mut harness = playable();
        harness.key_press(egui::Key::PageDown);
        harness.run();
        harness.key_press(egui::Key::Q);
        harness.run();
        harness.state_mut().take_requests();
        harness.state_mut().apply(Action::ToggleTicks);
        harness.run();
        let (from, _, _) = played(&mut harness);
        assert!((from - 1.8).abs() < 1e-9, "{from}");
        harness.state_mut().answer(Answer::Playhead(2.01));
        harness.run();
        assert_eq!(request(&mut harness), Request::Pause);
    }
    #[test]
    fn a_sound_change_during_an_audition_keeps_its_metronome() {
        let mut harness = playable();
        harness
            .state_mut()
            .apply(Action::Audition(ResolvedTime::from_seconds(0.0).unwrap()));
        harness.state_mut().take_requests();
        harness.state_mut().apply(Action::ToggleTicks);
        harness.run();
        let (_, _, clicks) = played(&mut harness);
        assert!(
            clicks
                .iter()
                .any(|(_, tone)| matches!(tone, Tone::Accent(_))),
            "{clicks:?}"
        );
    }
}
