//! Decoded song audio played through kira as the window asks.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use charter_audio::{Clicks, Track};
use charter_document::ResolvedTime;
use charter_session::{Answer, LoopRegion, Request, Ticket};
use kira::sound::PlaybackState;
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle, StaticSoundSettings};
use kira::sound::streaming::{StreamingSoundData, StreamingSoundHandle, StreamingSoundSettings};

use crate::report::chain;
use crate::stretch::{self, LeadCache, Pitch, Stretched};
use kira::{AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Frame, Tween};
use timestretch::SessionError;

/// The song's audio playing: as it is, sped like tape, or stretched so its speed changes while
/// its pitch stays put.
enum Playing {
    /// Playback whose pitch changes with speed.
    Plain(StaticSoundHandle),
    /// Playback stretched in time without changing pitch.
    Stretched {
        /// Kira's handle for the time-stretched stream.
        sound: StreamingSoundHandle<SessionError>,
        /// Ratio of source time to played time.
        rate: f64,
    },
}

impl Playing {
    /// Kira's current playback state, regardless of the sound type.
    fn state(&self) -> PlaybackState {
        match self {
            Self::Plain(sound) => sound.state(),
            Self::Stretched { sound, .. } => sound.state(),
        }
    }

    /// Where playback has got to, in seconds into the song's audio.
    fn position(&self) -> f64 {
        match self {
            Self::Plain(sound) => sound.position(),
            Self::Stretched { sound, rate } => {
                source_position(StretchedSeconds(sound.position()), PlaybackRate(*rate)).get()
            }
        }
    }

    /// Sets the playing sound's volume in decibels.
    fn set_volume(&mut self, volume: Decibels) {
        match self {
            Self::Plain(sound) => sound.set_volume(volume, Tween::default()),
            Self::Stretched { sound, .. } => sound.set_volume(volume, Tween::default()),
        }
    }

    /// Carries on from `to` seconds into the song's audio.
    fn seek_to(&mut self, to: f64) {
        match self {
            Self::Plain(sound) => sound.seek_to(to),
            Self::Stretched { sound, rate } => {
                sound.seek_to(stretched_position(SourceSeconds(to), PlaybackRate(*rate)).get());
            }
        }
    }

    /// Stops either type of playing sound.
    fn stop(&mut self) {
        match self {
            Self::Plain(sound) => sound.stop(Tween::default()),
            Self::Stretched { sound, .. } => sound.stop(Tween::default()),
        }
    }
}

/// `track` at `rate` with `pitch`, `clicks` mixed over it at their volumes in `volumes`, and
/// the volume kira plays it at: the music's without clicks, else none, the clicks carrying it.
fn stretched(
    track: &Arc<Track>,
    (rate, pitch): (f64, Pitch),
    clicks: &[(f64, charter_audio::Tone)],
    volumes: charter_audio::Volumes,
    cache: &mut LeadCache,
) -> (Result<Stretched, SessionError>, Option<Decibels>, f64) {
    let volume = clicks.is_empty().then(|| decibels(volumes.music));
    let music = if volume.is_some() {
        charter_audio::Gain::default()
    } else {
        volumes.music
    };
    let stretched = Stretched::new(Arc::clone(track), rate, pitch, cache);
    let rate = stretched.as_ref().map_or(rate, Stretched::rate);
    let clicks = Clicks::new(clicks, volumes, track.rate().get(), rate);
    let stretched = stretched.map(|stretched| stretched.with_clicks(clicks, music));
    (stretched, volume, rate)
}

/// Seconds on the original audio clock.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SourceSeconds(f64);

impl SourceSeconds {
    /// Raw seconds for audio APIs.
    const fn get(self) -> f64 {
        self.0
    }

    /// Not before the audio starts.
    const fn start(self) -> Self {
        Self(self.0.max(0.0))
    }
}

/// Seconds on the stretched playback stream's clock.
#[derive(Clone, Copy, Debug, PartialEq)]
struct StretchedSeconds(f64);

impl StretchedSeconds {
    /// Raw seconds for kira APIs.
    const fn get(self) -> f64 {
        self.0
    }
}

/// Ratio of source seconds to stretched playback seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PlaybackRate(f64);

impl PlaybackRate {
    /// Raw rate for player handles that keep public floats.
    const fn get(self) -> f64 {
        self.0
    }
}

/// Source seconds corresponding to `stretched_seconds` of stretched playback.
fn source_position(stretched_seconds: StretchedSeconds, rate: PlaybackRate) -> SourceSeconds {
    SourceSeconds(stretched_seconds.0 * rate.0)
}

/// Playback seconds corresponding to `source_seconds` of the original audio.
fn stretched_position(source_seconds: SourceSeconds, rate: PlaybackRate) -> StretchedSeconds {
    StretchedSeconds(source_seconds.0 / rate.0)
}

/// Audio accepted for the current song generation, ready for playback.
struct Playable {
    /// Session generation that selected this audio.
    ticket: Ticket,
    /// Source file used for playback error messages and timing search.
    file: PathBuf,
    /// Original decoded source, shared with timing search.
    track: Arc<Track>,
    /// Kira-ready sound frames.
    sound: StaticSoundData,
}

/// The audio device, the song's audio and the sound playing it.
#[derive(Default)]
pub(crate) struct Player {
    /// Lead measurements kept across plays by this player.
    leads: LeadCache,
    /// The output, opened on first use and retried after a failure.
    device: Option<Result<AudioManager<DefaultBackend>, String>>,
    /// Decoded audio and its playable sound.
    playable: Option<Playable>,
    /// Sound currently playing the song, if any.
    playing: Option<Playing>,
    /// A metronome sound being previewed, beside whatever else plays.
    previewing: Option<StaticSoundHandle>,
}

impl std::fmt::Debug for Player {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Player")
            .field("playable", &self.playable.as_ref().map(|audio| &audio.file))
            .field("playing", &self.playing.is_some())
            .finish_non_exhaustive()
    }
}

impl Player {
    /// Receives decoded audio without owning its decoding or analysis activity.
    pub(crate) fn accept(&mut self, ticket: Ticket, path: PathBuf, track: Arc<Track>) {
        self.playable = Some(Playable {
            ticket,
            file: path,
            sound: sound(&track),
            track,
        });
    }

    /// Stop the previous song when a different audio generation is requested.
    pub(crate) fn clear(&mut self, answers: &mut Vec<Answer>) {
        if self.playing.is_some() {
            self.stop();
            answers.push(Answer::PlaybackEnded);
        }
        self.playable = None;
    }
    /// Decoded source audio for the current load, not a resampled playback buffer.
    pub(crate) fn decoded_for(
        &self,
        file: &Path,
        audio_ticket: Option<Ticket>,
    ) -> Option<Arc<Track>> {
        let playable = self.playable.as_ref()?;
        (Some(playable.ticket) == audio_ticket && playable.file == file)
            .then(|| Arc::clone(&playable.track))
    }

    /// Reports playback position. Says whether another frame is needed.
    pub(crate) fn update(&mut self, answers: &mut Vec<Answer>) -> bool {
        let Some(sound) = &self.playing else {
            return false;
        };
        if sound.state() == PlaybackState::Stopped {
            self.playing = None;
            answers.push(Answer::PlaybackEnded);
            return false;
        }
        answers.push(Answer::Playhead(sound.position()));
        true
    }

    /// Serves playback requests, emitting answers for the host to dispatch.
    #[expect(
        clippy::too_many_lines,
        reason = "every request is named, and most are the caller's to answer"
    )]
    pub(crate) fn serve(&mut self, request: &Request, answers: &mut Vec<Answer>) {
        match request {
            Request::Play {
                from,
                rate,
                clicks,
                volumes,
                looping,
                keep_pitch,
            } => {
                let (from, rate, volumes, looping, keep_pitch) =
                    (*from, *rate, *volumes, *looping, *keep_pitch);
                self.stop();
                let Some(Playable {
                    file: path,
                    track,
                    sound: data,
                    ..
                }) = &self.playable
                else {
                    answers.push(Answer::PlaybackEnded);
                    return;
                };
                let pitch = if keep_pitch && stretch::keeps_pitch(rate) {
                    Some(Pitch::Kept)
                } else if (rate - 1.0).abs() > 1e-9 && !clicks.is_empty() {
                    // Clicks keep their own speed and pitch, so they go in after the song's.
                    Some(Pitch::FollowsSpeed)
                } else {
                    None
                };
                if let Some(pitch) = pitch {
                    let (stretched, volume, rate) =
                        stretched(track, (rate, pitch), clicks, volumes, &mut self.leads);
                    let path = path.clone();
                    self.play_stretched(&path, stretched, (from, rate, looping, volume), answers);
                    return;
                }
                let settings = StaticSoundSettings::new()
                    .start_position(from.seconds().max(0.0))
                    .playback_rate(rate);
                let settings = match looping {
                    Some(region) if region.end().seconds() > region.start().seconds().max(0.0) => {
                        settings
                            .loop_region(region.start().seconds().max(0.0)..region.end().seconds())
                    }
                    _ => settings,
                };
                // Clicks are mixed in with the music at its volume; alone, kira sets it, so it can
                // change as it plays.
                let settings = if clicks.is_empty() {
                    settings.volume(decibels(volumes.music))
                } else {
                    settings
                };
                // ponytail: clicks mix into a copy of the whole track on each play, tens of
                // milliseconds for a long song; play them as sounds of their own if that shows.
                let data = if clicks.is_empty() {
                    data.clone()
                } else {
                    sound(&charter_audio::mix(track, clicks, volumes))
                };
                let (path, data) = (path.clone(), data.with_settings(settings));
                let played = self.device().and_then(|device| {
                    device.play(data).map_err(|error| chain(&error).to_string())
                });
                match played {
                    Ok(sound) => self.playing = Some(Playing::Plain(sound)),
                    Err(why) => {
                        answers.push(Answer::PlaybackFailed { file: path, why });
                        answers.push(Answer::PlaybackEnded);
                    }
                }
            }
            Request::Volume(gain) => {
                if let Some(sound) = &mut self.playing {
                    sound.set_volume(decibels(*gain));
                }
            }
            Request::Preview { clicks, volumes } => {
                if let Some(mut sound) = self.previewing.take() {
                    sound.stop(Tween::default());
                }
                let data = sound(&preview(clicks, *volumes));
                let played = self.device().and_then(|device| {
                    device.play(data).map_err(|error| chain(&error).to_string())
                });
                self.previewing = preview_result(played, answers);
            }
            Request::Pause => self.stop(),
            Request::Seek(to) => {
                if let Some(sound) = &mut self.playing {
                    sound.seek_to(to.seconds().max(0.0));
                }
            }
            // Stretched audio changes speed by playing again, which the window asks for.
            Request::Rate(rate) => {
                if let Some(Playing::Plain(sound)) = &mut self.playing {
                    sound.set_playback_rate(*rate, Tween::default());
                }
            }
            Request::ReadClipboard { .. }
            | Request::Write { .. }
            | Request::SaveAs { .. }
            | Request::Open
            | Request::OpenPath { .. }
            | Request::LookAtSong { .. }
            | Request::ChooseSnapshotFolder
            | Request::ChooseFfmpeg
            | Request::DropAutosave
            | Request::CopyAudio { .. }
            | Request::ChooseAudio
            | Request::ChooseArtwork
            | Request::DecodeArtwork { .. }
            | Request::ReadArtwork { .. }
            | Request::ChooseTimingFile
            | Request::ChooseTracker { .. }
            | Request::ChooseImport { .. }
            | Request::ChooseExport { .. }
            | Request::WriteExport { .. }
            | Request::ReadTags { .. }
            | Request::FindTiming { .. }
            | Request::LoadAudio { .. }
            | Request::DownloadWeights { .. }
            | Request::InstallFfmpeg { .. }
            | Request::InstallTracker { .. }
            | Request::FindTimingOnCpu { .. } => {}
        }
    }

    /// Stops playback and releases its handle.
    fn stop(&mut self) {
        if let Some(mut sound) = self.playing.take() {
            sound.stop();
        }
    }

    /// Plays `stretched`, the audio of `path` at `rate` times its speed, from `from` seconds,
    /// looping between `looping`'s seconds when given, at `volume` unless the clicks mixed in
    /// carry it.
    fn play_stretched(
        &mut self,
        path: &Path,
        stretched: Result<Stretched, SessionError>,
        (from, rate, looping, volume): (ResolvedTime, f64, Option<LoopRegion>, Option<Decibels>),
        answers: &mut Vec<Answer>,
    ) {
        let stretched = match stretched {
            Ok(stretched) => stretched,
            Err(why) => {
                answers.push(Answer::PlaybackFailed {
                    file: path.to_path_buf(),
                    why: why.to_string(),
                });
                answers.push(Answer::PlaybackEnded);
                return;
            }
        };
        let rate = PlaybackRate(rate);
        let settings = StreamingSoundSettings::new()
            .start_position(stretched_position(SourceSeconds(from.seconds()).start(), rate).get());
        let settings = match volume {
            Some(volume) => settings.volume(volume),
            None => settings,
        };
        let settings = match looping {
            Some(region) if region.end().seconds() > region.start().seconds().max(0.0) => settings
                .loop_region(
                    stretched_position(SourceSeconds(region.start().seconds()).start(), rate).get()
                        ..stretched_position(SourceSeconds(region.end().seconds()), rate).get(),
                ),
            _ => settings,
        };
        let data = StreamingSoundData::from_decoder(stretched).with_settings(settings);
        let played = self
            .device()
            .and_then(|device| device.play(data).map_err(|error| chain(&error).to_string()));
        match played {
            Ok(sound) => {
                self.playing = Some(Playing::Stretched {
                    sound,
                    rate: rate.get(),
                });
            }
            Err(why) => {
                answers.push(Answer::PlaybackFailed {
                    file: path.to_path_buf(),
                    why,
                });
                answers.push(Answer::PlaybackEnded);
            }
        }
    }

    /// The output device, opened when needed and retried after a failure.
    fn device(&mut self) -> Result<&mut AudioManager<DefaultBackend>, String> {
        let device = get_or_retry(&mut self.device, || {
            AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())
                .map_err(|error| chain(&error).to_string())
        });
        device.map_err(|why| why.clone())
    }
}

/// Reuses a working device or retries `init` after a previous failure.
fn get_or_retry<T, E>(
    device: &mut Option<Result<T, E>>,
    init: impl FnOnce() -> Result<T, E>,
) -> Result<&mut T, &mut E> {
    if device.as_ref().is_some_and(Result::is_err) {
        *device = None;
    }
    device.get_or_insert_with(init).as_mut()
}

/// Retain a started preview, or report its failure without ending song playback.
fn preview_result<T>(played: Result<T, String>, answers: &mut Vec<Answer>) -> Option<T> {
    match played {
        Ok(sound) => Some(sound),
        Err(why) => {
            answers.push(Answer::Failed {
                why: format!("Metronome preview failed: {why}"),
            });
            None
        }
    }
}

/// `clicks` mixed over silence long enough to hold them.
fn preview(clicks: &[(f64, charter_audio::Tone)], volumes: charter_audio::Volumes) -> Track {
    const RATE: u32 = 44_100;
    let last = clicks.iter().map(|(at, _)| *at).fold(0.0, f64::max);
    let frames = preview_frames((last + 0.5).clamp(0.0, 10.0) * f64::from(RATE));
    charter_audio::mix(&Track::silence(RATE, frames), clicks, volumes)
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "preview duration is clamped to ten seconds"
)]
/// Truncates the clamped preview frame count to a buffer length.
const fn preview_frames(frames: f64) -> usize {
    frames as usize
}

/// `gain` as kira's volume, silent at its floor.
fn decibels(gain: charter_audio::Gain) -> Decibels {
    Decibels(gain.decibels(Decibels::SILENCE.0))
}

/// `track` as sound data kira plays.
fn sound(track: &Track) -> StaticSoundData {
    let frames: Arc<[Frame]> = track
        .frames()
        .iter()
        .map(|&[left, right]| Frame { left, right })
        .collect();
    StaticSoundData {
        sample_rate: track.rate().get(),
        frames,
        settings: StaticSoundSettings::default(),
        slice: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reopened_path_cannot_lend_its_previous_decoded_track() {
        let mut player = Player::default();
        let mut session = crate::test_support::song_session(
            "/s/song.json",
            br#"{"format_version":0,"ruleset":{"id":"sm","version":"0"},"metadata":{"title":"t","artist":"a","audio":"a.wav"},"timing":{"offset_seconds":0.0,"events":[{"tick":0,"kind":{"bpm":120.0}}]},"charts":[{"name":"Easy","lanes":4}]}"#,
        );
        session.update(charter_session::Action::CheckAudio);
        let previous = session.audio_ticket().unwrap();
        session.answer(Answer::Opened {
            path: "/s/song.json".into(),
            bytes: br#"{"format_version":0,"ruleset":{"id":"sm","version":"0"},"metadata":{"title":"t","artist":"a","audio":"a.wav"},"timing":{"offset_seconds":0.0,"events":[{"tick":0,"kind":{"bpm":120.0}}]},"charts":[{"name":"Easy","lanes":4}]}"#.to_vec(),
        });
        session.update(charter_session::Action::CheckAudio);
        let current = session.audio_ticket().unwrap();
        assert_ne!(previous, current);
        player.accept(
            previous,
            "/s/a.wav".into(),
            Arc::new(Track::silence(1000, 1000)),
        );
        assert!(
            player
                .decoded_for(Path::new("/s/a.wav"), Some(current))
                .is_none()
        );
        player.clear(&mut Vec::new());
        assert!(
            player
                .decoded_for(Path::new("/s/a.wav"), Some(previous))
                .is_none()
        );
    }

    #[test]
    fn a_preview_holds_every_click_and_a_moment_after() {
        let kit = charter_audio::Kit::StickClick;
        let clicks = [
            (0.0, charter_audio::Tone::Accent(kit)),
            (1.5, charter_audio::Tone::Beat(kit)),
        ];
        let track = preview(&clicks, charter_audio::Volumes::default());
        assert!((track.seconds() - 2.0).abs() < 1e-3);
        let heard = |from: usize, to: usize| {
            track.frames()[from..to]
                .iter()
                .any(|frame| frame[0].abs() > 0.01)
        };
        assert!(heard(0, 400));
        assert!(heard(66_150, 66_600));
    }

    #[test]
    fn preview_clicks_respect_the_metronome_volume_without_a_device() {
        let clicks = [(
            0.0,
            charter_audio::Tone::Beat(charter_audio::Kit::StickClick),
        )];
        let full = preview(&clicks, charter_audio::Volumes::default());
        let muted = preview(
            &clicks,
            charter_audio::Volumes {
                metronome: charter_audio::Gain::from(0.0),
                ..charter_audio::Volumes::default()
            },
        );
        assert!(full.frames().iter().any(|frame| frame[0].abs() > 0.01));
        assert!(
            muted
                .frames()
                .iter()
                .all(|frame| frame.iter().all(|sample| sample.abs() < f32::EPSILON))
        );
        assert!((decibels(charter_audio::Gain::from(0.5)).0 + 6.0206).abs() < 0.001);
        assert!((decibels(charter_audio::Gain::from(0.0)).0 - Decibels::SILENCE.0).abs() < 0.001);
    }

    #[test]
    fn stretched_positions_seeks_and_loop_bounds_use_the_audio_clock() {
        // At 1.6x, the stretched sound's clock runs for 2.5s over 4s of source.
        let fast = PlaybackRate(1.6);
        assert!((source_position(StretchedSeconds(2.5), fast).get() - 4.0).abs() < 1e-12);
        assert!((stretched_position(SourceSeconds(4.0), fast).get() - 2.5).abs() < 1e-12);
        assert!((stretched_position(SourceSeconds(8.0), fast).get() - 5.0).abs() < 1e-12);
        // The seek and loop start are clamped in source seconds before conversion.
        assert!(
            stretched_position(SourceSeconds(-2.0).start(), fast)
                .get()
                .abs()
                < 1e-12
        );
        let slow = PlaybackRate(0.75);
        assert!((source_position(StretchedSeconds(8.0), slow).get() - 6.0).abs() < 1e-12);
        assert!((stretched_position(SourceSeconds(6.0), slow).get() - 8.0).abs() < 1e-12);
        assert!(
            (stretched_position(SourceSeconds(13.7), PlaybackRate(1.37)).get() - 10.0).abs()
                < 1e-12
        );
    }

    #[test]
    fn an_audio_device_failure_is_retried_on_the_next_request() {
        let mut device: Option<Result<u8, &str>> = None;
        let mut attempts = 0;
        get_or_retry(&mut device, || {
            attempts += 1;
            Err("device not found")
        })
        .unwrap_err();
        let retried = get_or_retry(&mut device, || {
            attempts += 1;
            Ok(7)
        })
        .map(|device| *device);
        assert_eq!(retried.ok(), Some(7));
        assert_eq!(attempts, 2);
    }

    #[test]
    fn preview_failure_is_reported_without_ending_music() {
        let mut answers = vec![Answer::Playhead(1.0)];
        assert!(preview_result::<u8>(Err("device not found".to_owned()), &mut answers).is_none());
        assert!(matches!(
            answers.as_slice(),
            [Answer::Playhead(at), Answer::Failed { why }] if (*at - 1.0).abs() < f64::EPSILON && why.contains("device not found")
        ));
        assert_eq!(preview_result(Ok(7), &mut answers), Some(7));
    }

    #[test]
    fn play_with_nothing_loaded_ends_playback_at_once() {
        let mut player = Player::default();
        let mut answers = Vec::new();
        let play = Request::Play {
            from: ResolvedTime::from_seconds(0.0).unwrap(),
            rate: 1.0,
            clicks: Vec::new(),
            volumes: charter_audio::Volumes::default(),
            looping: None,
            keep_pitch: true,
        };
        player.serve(&play, &mut answers);
        assert!(player.playing.is_none());
        assert!(matches!(answers.as_slice(), [Answer::PlaybackEnded]));
        assert!(player.device.is_none());
    }

    #[test]
    fn idle_transport_requests_never_open_the_audio_device() {
        let mut player = Player::default();
        let mut answers = Vec::new();
        for request in [
            Request::Seek(ResolvedTime::from_seconds(-4.0).unwrap()),
            Request::Volume(charter_audio::Gain::default()),
            Request::Rate(1.5),
            Request::Pause,
        ] {
            player.serve(&request, &mut answers);
        }
        assert!(player.device.is_none());
        assert!(player.playing.is_none());
        assert!(answers.is_empty());
    }

    #[test]
    #[expect(
        clippy::little_endian_bytes,
        reason = "the WAV and RIFF test fixture uses little-endian fields"
    )]
    fn a_track_becomes_sound_of_the_same_frames_and_rate() {
        // A one-frame 16-bit stereo WAV at 8000 Hz.
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&40_u32.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        for field in [1_u16, 2] {
            wav.extend_from_slice(&field.to_le_bytes());
        }
        wav.extend_from_slice(&8000_u32.to_le_bytes());
        wav.extend_from_slice(&32000_u32.to_le_bytes());
        for field in [4_u16, 16] {
            wav.extend_from_slice(&field.to_le_bytes());
        }
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&4_u32.to_le_bytes());
        for sample in [16384_i16, -16384] {
            wav.extend_from_slice(&sample.to_le_bytes());
        }
        let track = Track::decode(wav, Some("wav")).unwrap();
        let data = sound(&track);
        assert_eq!(data.sample_rate, 8000);
        assert_eq!(data.frames.len(), 1);
        assert!((data.frames[0].left - 0.5).abs() < 1e-3);
        assert!((data.frames[0].right + 0.5).abs() < 1e-3);
    }
}
