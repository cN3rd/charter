//! The song's audio, loaded off the window's thread and played through kira as the window asks.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use charter_audio::{Clicks, Onset, Peaks, Spectrum, Track};
use charter_core::ResolvedTime;
use charter_session::Session;
use charter_session::{Answer, AudioJob, LoopRegion, Request, Ticket};
use kira::sound::PlaybackState;
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle, StaticSoundSettings};
use kira::sound::streaming::{StreamingSoundData, StreamingSoundHandle, StreamingSoundSettings};

use crate::report::chain;
use crate::stretch::{self, LeadCache, Pitch, Stretched};
use kira::{AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Frame, Tween};

/// What the loading thread sends: kept peaks as soon as they are read, then the audio, with its
/// peaks unless they came first, then its frequencies, then its onsets, which take longest.
enum Loaded {
    /// Boundary between decoding and analysis; no user-visible result.
    Heartbeat,
    /// Audio envelope available before the remaining analyses finish.
    Peaks(Peaks),
    /// Decoded audio and any envelope not already sent.
    Audio(Result<(Arc<Track>, Option<Peaks>), String>),
    /// Frequency analysis of the decoded audio.
    Spectrum(Spectrum),
    /// Detected transients in the decoded audio.
    Onsets(Arc<[Onset]>),
}

/// The song's audio playing: as it is, sped like tape, or stretched so its speed changes while
/// its pitch stays put.
enum Playing {
    /// Playback whose pitch changes with speed.
    Plain(StaticSoundHandle),
    /// Playback stretched in time without changing pitch.
    Stretched {
        /// Kira's handle for the time-stretched stream.
        sound: StreamingSoundHandle<std::convert::Infallible>,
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
) -> (Option<Stretched>, Option<Decibels>) {
    let volume = clicks.is_empty().then(|| decibels(volumes.music));
    let music = if volume.is_some() {
        charter_audio::Gain::default()
    } else {
        volumes.music
    };
    let clicks = Clicks::new(clicks, volumes, track.rate().get(), rate);
    let stretched = Stretched::new(Arc::clone(track), rate, pitch, cache)
        .map(|stretched| stretched.with_clicks(clicks, music));
    (stretched, volume)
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

/// A file being decoded, and where its results arrive.
type Loading = (Ticket, PathBuf, Receiver<Loaded>);

/// The audio device, the song's audio and the sound playing it.
pub(crate) struct Player {
    /// Lead measurements kept across plays by this player.
    leads: LeadCache,
    /// The output, opened on first use and retried after a failure.
    device: Option<Result<AudioManager<DefaultBackend>, String>>,
    /// Reads and decodes an audio file.
    load: fn(&Path) -> Result<Track, String>,
    /// Whether loading happens on the caller's thread, as in tests, rather than on its own.
    inline: bool,
    /// Background decoder job and its results, if audio is loading.
    loading: Option<Loading>,
    /// The audio, decoded and as sound kira plays.
    loaded: Option<(Ticket, PathBuf, Arc<Track>, StaticSoundData)>,
    /// Audio that failed to load, which is not tried again until the window wants other audio.
    failed: Option<PathBuf>,
    /// Sound currently playing the song, if any.
    playing: Option<Playing>,
    /// A metronome sound being previewed, beside whatever else plays.
    previewing: Option<StaticSoundHandle>,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            leads: LeadCache::default(),
            device: None,
            load,
            inline: false,
            loading: None,
            loaded: None,
            failed: None,
            playing: None,
            previewing: None,
        }
    }
}

impl std::fmt::Debug for Player {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Player")
            .field("loading", &self.loading.as_ref().map(|(_, path, _)| path))
            .field("loaded", &self.loaded.as_ref().map(|(_, path, ..)| path))
            .field("failed", &self.failed)
            .field("playing", &self.playing.is_some())
            .finish_non_exhaustive()
    }
}

impl Player {
    /// Decoded source audio for the current load, not a resampled playback buffer.
    pub(crate) fn decoded_for(
        &self,
        file: &Path,
        audio_ticket: Option<Ticket>,
    ) -> Option<Arc<Track>> {
        let (ticket, path, track, _) = self.loaded.as_ref()?;
        (Some(*ticket) == audio_ticket && path == file).then(|| Arc::clone(track))
    }

    /// Reports load results and playback position. Loading starts only with a
    /// [`Request::LoadAudio`] carrying its ticket. Says whether another frame is needed.
    pub(crate) fn update(&mut self, answers: &mut Vec<Answer>) -> bool {
        self.receive_loaded(answers);
        // ponytail: repaint during loading; wake on channel sends if idle redraws matter.
        let loading = self.loading.is_some();
        let Some(sound) = &self.playing else {
            return loading;
        };
        if sound.state() == PlaybackState::Stopped {
            self.playing = None;
            answers.push(Answer::PlaybackEnded);
            return loading;
        }
        answers.push(Answer::Playhead(sound.position()));
        true
    }

    /// Starts loading `wanted`, replacing any current audio and ending playback if needed.
    pub(crate) fn replace_audio(
        &mut self,
        ticket: Ticket,
        wanted: Option<PathBuf>,
        session: &Session,
        answers: &mut Vec<Answer>,
    ) {
        if self.playing.is_some() {
            self.stop();
            answers.push(Answer::PlaybackEnded);
        }
        self.loaded = None;
        self.failed = None;
        let project = session.opened().and_then(|open| open.editing.song_folder());
        self.loading = wanted
            .map(|path| start_loading(ticket, path, project.as_deref(), self.load, self.inline));
    }

    /// Receives every result that has arrived from the current loading job.
    fn receive_loaded(&mut self, answers: &mut Vec<Answer>) {
        if let Some((requested, path, receive)) = &self.loading {
            let ticket = *requested;
            // Everything that has arrived, in order: peaks, the audio, its frequencies, its onsets.
            let mut done = false;
            loop {
                match receive.try_recv() {
                    Ok(Loaded::Heartbeat) => {}
                    Ok(Loaded::Peaks(peaks)) => answers.push(Answer::Audio {
                        ticket,
                        result: AudioJob::WaveformReady {
                            file: path.clone(),
                            peaks: Arc::new(peaks),
                        },
                    }),
                    Ok(Loaded::Onsets(onsets)) => answers.push(Answer::Audio {
                        ticket,
                        result: AudioJob::OnsetsReady {
                            file: path.clone(),
                            onsets,
                        },
                    }),
                    Ok(Loaded::Spectrum(spectrum)) => {
                        answers.push(Answer::Audio {
                            ticket,
                            result: AudioJob::SpectrumReady {
                                file: path.clone(),
                                spectrum: Arc::new(spectrum),
                            },
                        });
                    }
                    Ok(Loaded::Audio(Ok((track, peaks)))) => {
                        answers.push(Answer::Audio {
                            ticket,
                            result: AudioJob::Ready {
                                file: path.clone(),
                                seconds: track.seconds(),
                            },
                        });
                        if let Some(peaks) = peaks {
                            answers.push(Answer::Audio {
                                ticket,
                                result: AudioJob::WaveformReady {
                                    file: path.clone(),
                                    peaks: Arc::new(peaks),
                                },
                            });
                        }
                        let data = sound(&track);
                        self.loaded = Some((ticket, path.clone(), track, data));
                    }
                    Ok(Loaded::Audio(Err(why))) => {
                        answers.push(Answer::Audio {
                            ticket,
                            result: AudioJob::Failed {
                                file: path.clone(),
                                why,
                            },
                        });
                        self.failed = Some(path.clone());
                        done = true;
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        if self.loaded.is_none() {
                            answers.push(Answer::Audio {
                                ticket,
                                result: AudioJob::Failed {
                                    file: path.clone(),
                                    why: "loading stopped".to_owned(),
                                },
                            });
                            self.failed = Some(path.clone());
                        }
                        done = true;
                        break;
                    }
                }
            }
            if done {
                self.loading = None;
            }
        }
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
                let Some((_, path, track, data)) = &self.loaded else {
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
                    let (stretched, volume) =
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
                // A preview that cannot play says nothing: playing the song says why.
                self.previewing = self.device().ok().and_then(|device| device.play(data).ok());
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
            Request::Write { .. }
            | Request::SaveAs { .. }
            | Request::Open
            | Request::OpenPath { .. }
            | Request::ChooseSnapshotFolder
            | Request::ChooseFfmpeg
            | Request::DropAutosave
            | Request::CopyAudio { .. }
            | Request::ChooseAudio
            | Request::ChooseArtwork
            | Request::DecodeArtwork { .. }
            | Request::ReadArtwork { .. }
            | Request::ChooseTimingFile
            | Request::ChooseImport { .. }
            | Request::ChooseExport { .. }
            | Request::WriteExport { .. }
            | Request::ReadTags { .. }
            | Request::FindTiming { .. }
            | Request::LoadAudio { .. }
            | Request::DownloadWeights { .. }
            | Request::InstallFfmpeg { .. }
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
        stretched: Option<Stretched>,
        (from, rate, looping, volume): (ResolvedTime, f64, Option<LoopRegion>, Option<Decibels>),
        answers: &mut Vec<Answer>,
    ) {
        let Some(stretched) = stretched else {
            answers.push(Answer::PlaybackFailed {
                file: path.to_path_buf(),
                why: "its sample rate cannot be played at another speed".to_owned(),
            });
            answers.push(Answer::PlaybackEnded);
            return;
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

/// Reads and decodes the file at `path`.
fn load(path: &Path) -> Result<Track, String> {
    let bytes = std::fs::read(path).map_err(|error| chain(&error).to_string())?;
    let extension = path.extension().and_then(|extension| extension.to_str());
    Track::decode(bytes, extension).map_err(|error| chain(&error).to_string())
}

/// Starts the audio loading job for `path`, either inline for tests or on a worker thread.
fn start_loading(
    ticket: Ticket,
    path: PathBuf,
    project: Option<&Path>,
    load: fn(&Path) -> Result<Track, String>,
    inline: bool,
) -> Loading {
    let (send, receive) = std::sync::mpsc::channel();
    let file = PathBuf::clone(&path);
    let (cache, onset_cache) = if inline {
        (None, None)
    } else {
        let at = |kind: &str| cache_file(project, &file, kind);
        (at("peaks"), at("onsets"))
    };
    // The peaks are read or worked out beside the decoding, off the window's thread.
    let summarize = move || summarize(load, &file, (cache, onset_cache), &send);
    if inline {
        summarize();
    } else {
        std::thread::spawn(summarize);
    }
    (ticket, path, receive)
}

/// Reads `file` with `load` and sends what the window needs of it through `send`, as the loading
/// thread does: peaks kept at the first of `caches` as soon as they are read, then the audio with
/// its peaks unless they came first, then its frequencies, then its onsets, kept at the second.
fn summarize(
    load: fn(&Path) -> Result<Track, String>,
    file: &Path,
    (cache, onset_cache): (Option<PathBuf>, Option<PathBuf>),
    send: &std::sync::mpsc::Sender<Loaded>,
) {
    if send.send(Loaded::Heartbeat).is_err() {
        return;
    }
    let disk = crate::disk::Real;
    let source = cache.as_ref().and_then(|_| std::fs::read(file).ok());
    let source = source.map(|bytes| charter_audio::fingerprint(&bytes));
    let kept = cache
        .as_deref()
        .zip(source)
        .and_then(|(cache, source)| kept_peaks(&disk, cache, source));
    let had = kept.is_some();
    if let Some(peaks) = kept
        && send.send(Loaded::Peaks(peaks)).is_err()
    {
        return;
    }
    let audio = load(file).map(|track| {
        let peaks = (!had).then(|| Peaks::of(&track));
        if let (Some(cache), Some(source), Some(peaks)) = (&cache, source, &peaks) {
            keep_peaks(&disk, cache, source, peaks);
        }
        (Arc::new(track), peaks)
    });
    let track = audio.as_ref().ok().map(|(track, _)| Arc::clone(track));
    if send.send(Loaded::Audio(audio)).is_err() {
        return;
    }
    let Some(track) = track else {
        return;
    };
    // ponytail: worked out on every load, a few tenths of a second a song; keep it in the cache
    // beside the peaks if that shows.
    if send.send(Loaded::Spectrum(Spectrum::of(&track))).is_err() {
        return;
    }
    let cached_onsets = onset_cache
        .as_deref()
        .zip(source)
        .and_then(|(onset_file, source)| kept_onsets(&disk, onset_file, source));
    let onsets = cached_onsets.unwrap_or_else(|| {
        let found: Arc<[Onset]> = charter_audio::onsets(&track).into();
        if let (Some(onset_file), Some(source)) = (&onset_cache, source) {
            keep_onsets(&disk, onset_file, source, &found);
        }
        found
    });
    drop(send.send(Loaded::Onsets(onsets)));
}

/// Where what is worked out from `audio`, of the `kind` such as `peaks`, is kept: in the `cache`
/// folder of the song's project folder `project`, when the audio is in it, so nothing is written
/// among the user's own music.
fn cache_file(project: Option<&Path>, audio: &Path, kind: &str) -> Option<PathBuf> {
    let project = project?;
    let relative = audio.strip_prefix(project).ok()?;
    if relative.file_name().is_none()
        || !relative
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
    {
        return None;
    }
    let mut name = relative.as_os_str().to_owned();
    name.push(".");
    name.push(kind);
    Some(project.join("cache").join(name))
}

/// The peaks kept at `cache` for the audio whose fingerprint is `source`, if they are there,
/// whole and of it.
fn kept_peaks(disk: &impl crate::disk::Disk, cache: &Path, source: u64) -> Option<Peaks> {
    let bytes = disk.read(cache).ok()?;
    Peaks::from_bytes(&bytes, source)
}

/// Keeps `peaks` at `cache` for next time. A cache that cannot be written is not worth saying so:
/// the peaks are only worked out again.
fn keep_peaks(disk: &impl crate::disk::Disk, cache: &Path, source: u64, peaks: &Peaks) {
    drop(crate::disk::write_cache(
        disk,
        cache,
        &peaks.to_bytes(source),
    ));
}

/// The onsets kept at `cache` for the audio whose fingerprint is `source`, if they are there,
/// whole and of it.
fn kept_onsets(disk: &impl crate::disk::Disk, cache: &Path, source: u64) -> Option<Arc<[Onset]>> {
    let bytes = disk.read(cache).ok()?;
    charter_audio::onsets_from_bytes(&bytes, source)
}

/// Keeps `onsets` at `cache` for next time; a cache that cannot be written only costs finding
/// them again.
fn keep_onsets(disk: &impl crate::disk::Disk, cache: &Path, source: u64, onsets: &[Onset]) {
    drop(crate::disk::write_cache(
        disk,
        cache,
        &charter_audio::onsets_to_bytes(onsets, source),
    ));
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

    #[expect(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        reason = "test-only sample phase approximation"
    )]
    fn offset_as_f32(offset: usize) -> f32 {
        offset as f32
    }

    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A song in `sm`, which opens read-only without its plugin, naming `a.wav`.
    const SONG: &[u8] = br#"{ "format_version": 0, "ruleset": { "id": "sm", "version": "0" },
        "metadata": { "title": "t", "artist": "a", "audio": "a.wav" },
        "timing": { "offset_seconds": 0.0, "events": [ { "tick": 0, "kind": { "bpm": 120.0 } } ] },
        "charts": [ { "name": "Easy", "lanes": 4 } ] }"#;

    fn song_session() -> Session {
        let mut session = crate::test_support::song_session("/s/song.json", SONG);
        session.update(charter_session::Action::CheckAudio);
        session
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
    fn peaks_are_kept_in_the_project_folder_only_for_audio_beside_the_song() {
        let project = Some(Path::new("/s/Song"));
        assert_eq!(
            cache_file(project, Path::new("/s/Song/a.ogg"), "peaks"),
            Some(PathBuf::from("/s/Song/cache/a.ogg.peaks"))
        );
        assert_eq!(
            cache_file(project, Path::new("/music/a.ogg"), "peaks"),
            None
        );
        assert_eq!(cache_file(None, Path::new("/s/Song/a.ogg"), "peaks"), None);
    }

    #[test]
    fn nested_project_audio_has_its_own_cache_without_writing_outside_the_project() {
        let project = Some(Path::new("/s/Song"));
        assert_eq!(
            cache_file(project, Path::new("/s/Song/assets/a.ogg"), "peaks"),
            Some(PathBuf::from("/s/Song/cache/assets/a.ogg.peaks"))
        );
        assert_eq!(
            cache_file(project, Path::new("/s/Song/alternate/a.ogg"), "peaks"),
            Some(PathBuf::from("/s/Song/cache/alternate/a.ogg.peaks"))
        );
        assert_eq!(
            cache_file(project, Path::new("/s/Song/../other/a.ogg"), "peaks"),
            None
        );
    }

    #[test]
    fn peaks_worked_out_once_are_read_back_for_the_same_audio_and_not_for_other() {
        use crate::disk::memory::Memory;
        let disk = Memory::with(&[("/s/a.ogg", b"audio")]);
        let cache = Path::new("/s/cache/a.ogg.peaks");
        let source = charter_audio::fingerprint(b"audio");
        assert_eq!(kept_peaks(&disk, cache, source), None);
        let peaks = Peaks::of(&Track::silence(1000, 2000));
        keep_peaks(&disk, cache, source, &peaks);
        assert_eq!(kept_peaks(&disk, cache, source), Some(peaks));
        assert_eq!(kept_peaks(&disk, cache, source + 1), None);
    }

    #[test]
    fn audio_that_loads_gives_the_window_its_onsets_after_it() {
        let mut player = player(clicking);
        let mut session = song_session();
        let mut answers = Vec::new();
        crate::test_support::start_audio(&mut player, &mut session, &mut answers);
        player.update(&mut answers);
        let Some(Answer::Audio { result: AudioJob::OnsetsReady { onsets, .. }, .. }) = answers
            .iter()
            .find(|answer| matches!(answer, Answer::Audio { result: AudioJob::OnsetsReady { file, .. }, .. } if file == Path::new("/s/a.wav")))
        else {
            panic!("onsets missing: {answers:?}");
        };
        let strong = onsets.iter().filter(|onset| onset.strength > 0.2).count();
        assert_eq!(strong, 2, "{onsets:?}");
        assert!((onsets[0].seconds - 0.5).abs() < 0.002);
    }

    #[test]
    fn onsets_kept_are_read_back_for_the_same_audio() {
        use crate::disk::memory::Memory;
        let disk = Memory::default();
        let cache = Path::new("/s/cache/a.ogg.onsets");
        assert_eq!(kept_onsets(&disk, cache, 3), None);
        let found = [Onset {
            seconds: 0.5,
            strength: 1.0,
        }];
        keep_onsets(&disk, cache, 3, &found);
        assert_eq!(kept_onsets(&disk, cache, 3).as_deref(), Some(&found[..]));
        assert_eq!(kept_onsets(&disk, cache, 4), None);
    }

    #[test]
    fn damaged_or_unreadable_summaries_are_recomputed_instead_of_reused() {
        use crate::disk::memory::Memory;
        let cache = Path::new("/s/cache/a.wav.peaks");
        let onset_cache = Path::new("/s/cache/a.wav.onsets");
        let peaks = Peaks::of(&Track::silence(1000, 2000));
        let onsets = [Onset {
            seconds: 0.25,
            strength: 0.8,
        }];
        let disk = Memory::with(&[
            ("/s/cache/a.wav.peaks", b"truncated"),
            ("/s/cache/a.wav.onsets", b"truncated"),
        ]);
        assert_eq!(kept_peaks(&disk, cache, 7), None);
        assert_eq!(kept_onsets(&disk, onset_cache, 7), None);
        keep_peaks(&disk, cache, 7, &peaks);
        keep_onsets(&disk, onset_cache, 7, &onsets);
        assert_eq!(kept_peaks(&disk, cache, 7), Some(peaks));
        assert_eq!(
            kept_onsets(&disk, onset_cache, 7).as_deref(),
            Some(&onsets[..])
        );
        assert_eq!(kept_peaks(&disk, cache, 8), None);
        assert_eq!(kept_onsets(&disk, onset_cache, 8), None);

        let disk = Memory {
            unreadable: vec![cache.to_path_buf(), onset_cache.to_path_buf()],
            ..disk
        };
        assert_eq!(kept_peaks(&disk, cache, 7), None);
        assert_eq!(kept_onsets(&disk, onset_cache, 7), None);
    }

    #[test]
    fn a_cache_write_failure_leaves_previous_summaries_intact() {
        use crate::disk::memory::Memory;
        let peak_path = Path::new("/s/cache/a.wav.peaks");
        let onset_path = Path::new("/s/cache/a.wav.onsets");
        let peaks = Peaks::of(&Track::silence(1000, 2000));
        let onsets = [Onset {
            seconds: 0.5,
            strength: 1.0,
        }];
        let disk = Memory::default();
        keep_peaks(&disk, peak_path, 4, &peaks);
        keep_onsets(&disk, onset_path, 4, &onsets);
        let disk = Memory {
            stuck: true,
            ..disk
        };
        keep_peaks(&disk, peak_path, 5, &peaks);
        keep_onsets(&disk, onset_path, 5, &onsets);
        assert_eq!(kept_peaks(&disk, peak_path, 4), Some(peaks));
        assert_eq!(
            kept_onsets(&disk, onset_path, 4).as_deref(),
            Some(&onsets[..])
        );
        assert_eq!(disk.get("/s/cache/a.wav.peaks.partial"), None);
        assert_eq!(disk.get("/s/cache/a.wav.onsets.partial"), None);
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

    #[expect(clippy::unnecessary_wraps, reason = "matches the loader signature")]
    fn clicking(_: &Path) -> Result<Track, String> {
        let mut frames = vec![[0.0_f32; 2]; 44_100 * 2];
        for start in [22_050, 44_100] {
            for (offset, frame) in frames.iter_mut().skip(start).take(1500).enumerate() {
                let t = offset_as_f32(offset) / 44_100.0;
                let sample = (std::f32::consts::TAU * 2000.0 * t).sin() * (-t / 0.008).exp();
                *frame = [sample * 0.8; 2];
            }
        }
        Ok(Track::from_frames(44_100, frames))
    }

    static FAILED_LOADS: AtomicUsize = AtomicUsize::new(0);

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
    fn a_dropped_audio_receiver_prevents_decoding_from_starting() {
        #[expect(
            clippy::panic_in_result_fn,
            reason = "decoding must not start after its receiver has been dropped"
        )]
        fn must_not_decode(_: &Path) -> Result<Track, String> {
            panic!("superseded audio should not be decoded");
        }
        let (send, receive) = std::sync::mpsc::channel();
        drop(receive);
        summarize(must_not_decode, Path::new("gone.ogg"), (None, None), &send);
    }

    fn failing(_: &Path) -> Result<Track, String> {
        FAILED_LOADS.fetch_add(1, Ordering::SeqCst);
        Err("no such file".to_owned())
    }

    #[expect(clippy::unnecessary_wraps, reason = "matches the loader signature")]
    fn silent(_: &Path) -> Result<Track, String> {
        Ok(Track::silence(1000, 2000))
    }

    fn player(load: fn(&Path) -> Result<Track, String>) -> Player {
        Player {
            load,
            inline: true,
            ..Player::default()
        }
    }

    #[test]
    fn audio_that_fails_to_load_is_reported_once_and_not_loaded_again() {
        let mut player = player(failing);
        let mut session = song_session();
        let mut answers = Vec::new();
        let before = FAILED_LOADS.load(Ordering::SeqCst);
        crate::test_support::start_audio(&mut player, &mut session, &mut answers);
        for _ in 0..5 {
            player.update(&mut answers);
        }
        assert_eq!(FAILED_LOADS.load(Ordering::SeqCst) - before, 1);
        assert!(answers.iter().any(|answer| matches!(answer, Answer::Audio { result: AudioJob::Failed { file, why }, .. } if file == Path::new("/s/a.wav") && why.contains("no such file"))));
    }

    #[test]
    fn audio_that_loads_is_kept_as_sound_ready_to_play() {
        let mut player = player(silent);
        let mut session = song_session();
        let mut answers = Vec::new();
        crate::test_support::start_audio(&mut player, &mut session, &mut answers);
        player.update(&mut answers);
        player.update(&mut answers);
        let (_, path, _, data) = player.loaded.as_ref().unwrap();
        assert_eq!(path, Path::new("/s/a.wav"));
        assert_eq!(data.frames.len(), 2000);
        assert!(answers.iter().any(|answer| matches!(answer, Answer::Audio { result: AudioJob::Ready { file, .. }, .. } if file == Path::new("/s/a.wav"))));
        assert!(!answers.iter().any(|answer| matches!(
            answer,
            Answer::Audio {
                result: AudioJob::Failed { .. },
                ..
            }
        )));
    }

    #[test]
    fn finder_borrows_only_the_current_audio_generation() {
        let mut player = player(silent);
        let mut session = song_session();
        let mut answers = Vec::new();
        let ticket = session.audio_ticket();
        assert!(player.decoded_for(Path::new("/s/a.wav"), ticket).is_none());
        crate::test_support::start_audio(&mut player, &mut session, &mut answers);
        player.update(&mut answers);
        assert!(player.decoded_for(Path::new("/s/a.wav"), ticket).is_some());
        let borrowed = player.decoded_for(Path::new("/s/a.wav"), ticket).unwrap();
        assert_eq!(borrowed.rate().get(), 1000);
        assert!(player.decoded_for(Path::new("/s/b.wav"), ticket).is_none());
        session.answer(Answer::Opened {
            path: "/s/other.json".into(),
            bytes: SONG.to_vec(),
        });
        session.update(charter_session::Action::CheckAudio);
        assert_ne!(ticket, session.audio_ticket());
        assert!(
            player
                .decoded_for(Path::new("/s/a.wav"), session.audio_ticket())
                .is_none()
        );
    }

    #[test]
    fn audio_that_loads_gives_the_window_its_waveform() {
        let mut player = player(silent);
        let mut session = song_session();
        let mut answers = Vec::new();
        crate::test_support::start_audio(&mut player, &mut session, &mut answers);
        player.update(&mut answers);
        player.update(&mut answers);
        assert!(answers.iter().any(|answer| matches!(answer, Answer::Audio { result: AudioJob::WaveformReady { file, peaks }, .. } if file == Path::new("/s/a.wav") && **peaks == Peaks::of(&Track::silence(1000, 2000)))));
    }

    #[test]
    fn loading_audio_requests_another_frame_without_user_input() {
        let mut player = player(silent);
        let mut answers = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();
        player.loading = Some((
            crate::test_support::ticket(),
            PathBuf::from("/s/a.wav"),
            receive,
        ));
        assert!(player.update(&mut answers));
        assert!(answers.is_empty());
        drop(send);
    }

    #[test]
    fn a_worker_that_stops_before_audio_reports_failure_and_can_load_another_song() {
        let mut player = player(silent);
        let mut answers = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();
        player.loading = Some((
            crate::test_support::ticket(),
            PathBuf::from("/s/a.wav"),
            receive,
        ));
        drop(send);
        assert!(!player.update(&mut answers));
        assert!(answers.iter().any(|answer| matches!(answer, Answer::Audio { result: AudioJob::Failed { file, why }, .. } if file == Path::new("/s/a.wav") && why == "loading stopped")));
        assert_eq!(player.failed.as_deref(), Some(Path::new("/s/a.wav")));
        assert!(player.loaded.is_none());

        let mut session = crate::test_support::song_session(
            "/s/other.json",
            &std::str::from_utf8(SONG)
                .unwrap()
                .replace("a.wav", "b.wav")
                .into_bytes(),
        );
        session.update(charter_session::Action::CheckAudio);
        crate::test_support::start_audio(&mut player, &mut session, &mut answers);
        player.update(&mut answers);
        assert_eq!(
            player.loaded.as_ref().map(|(_, path, ..)| path.as_path()),
            Some(Path::new("/s/b.wav"))
        );
        assert_eq!(player.failed, None);
    }

    #[test]
    fn a_worker_that_stops_after_audio_keeps_the_usable_track() {
        let mut player = player(silent);
        let mut answers = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();
        send.send(Loaded::Audio(Ok((
            Arc::new(Track::silence(1000, 2000)),
            None,
        ))))
        .unwrap();
        drop(send);
        player.loading = Some((
            crate::test_support::ticket(),
            PathBuf::from("/s/a.wav"),
            receive,
        ));
        assert!(!player.update(&mut answers));
        assert_eq!(
            player.loaded.as_ref().map(|(_, path, ..)| path.as_path()),
            Some(Path::new("/s/a.wav"))
        );
        assert!(player.failed.is_none());
        assert!(answers.iter().any(|answer| matches!(answer, Answer::Audio { result: AudioJob::Ready { file, .. }, .. } if file == Path::new("/s/a.wav"))));
        assert!(!answers.iter().any(|answer| matches!(
            answer,
            Answer::Audio {
                result: AudioJob::Failed { .. },
                ..
            }
        )));
    }

    #[test]
    fn cached_peaks_arrive_before_a_failed_decode_and_failure_stops_loading() {
        let mut player = player(silent);
        let mut answers = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();
        send.send(Loaded::Peaks(Peaks::of(&Track::silence(1000, 2000))))
            .unwrap();
        send.send(Loaded::Audio(Err("invalid audio".to_owned())))
            .unwrap();
        drop(send);
        player.loading = Some((
            crate::test_support::ticket(),
            PathBuf::from("/s/a.wav"),
            receive,
        ));
        assert!(!player.update(&mut answers));
        assert!(
            matches!(answers.as_slice(), [Answer::Audio { result: AudioJob::WaveformReady { file, .. }, .. }, Answer::Audio { result: AudioJob::Failed { file: failed, why }, .. }] if file == Path::new("/s/a.wav") && failed == file && why == "invalid audio")
        );
        assert_eq!(player.failed.as_deref(), Some(Path::new("/s/a.wav")));
        assert!(player.loaded.is_none());
        assert!(player.loading.is_none());
    }

    #[test]
    fn messages_for_audio_no_longer_requested_do_not_replace_the_current_song() {
        let mut player = player(silent);
        let mut session = crate::test_support::song_session(
            "/s/other.json",
            &std::str::from_utf8(SONG)
                .unwrap()
                .replace("a.wav", "b.wav")
                .into_bytes(),
        );
        session.update(charter_session::Action::CheckAudio);
        let mut answers = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();
        send.send(Loaded::Audio(Ok((
            Arc::new(Track::silence(1000, 9000)),
            None,
        ))))
        .unwrap();
        player.loading = Some((
            crate::test_support::ticket(),
            PathBuf::from("/s/a.wav"),
            receive,
        ));
        crate::test_support::start_audio(&mut player, &mut session, &mut answers);
        player.update(&mut answers);
        assert_eq!(
            player.loaded.as_ref().map(|(_, path, ..)| path.as_path()),
            Some(Path::new("/s/b.wav"))
        );
        assert_eq!(
            player
                .loaded
                .as_ref()
                .map(|(_, _, _, data)| data.frames.len()),
            Some(2000)
        );
        assert!(!answers.iter().any(|answer| matches!(answer, Answer::Audio { result: AudioJob::Ready { file, .. }, .. } if file == Path::new("/s/a.wav"))));
        drop(send);
    }

    #[test]
    fn a_live_old_decoder_cannot_report_under_the_new_songs_ticket() {
        let mut session = song_session();
        session.update(charter_session::Action::CheckAudio);
        let first = session.take_requests();
        let [
            Request::LoadAudio {
                ticket: previous, ..
            },
        ] = first.as_slice()
        else {
            panic!("expected first load");
        };
        let old = *previous;
        session.answer(Answer::Opened {
            path: "/s/song.json".into(),
            bytes: SONG.to_vec(),
        });
        session.update(charter_session::Action::CheckAudio);
        let second = session.take_requests();
        let [
            Request::DropAutosave,
            Request::LoadAudio {
                ticket: current, ..
            },
        ] = second.as_slice()
        else {
            panic!("expected replacement load");
        };
        let (send, receive) = std::sync::mpsc::channel();
        let mut player = Player {
            loading: Some((old, "/s/a.wav".into(), receive)),
            ..Player::default()
        };
        send.send(Loaded::Peaks(Peaks::of(&Track::silence(1000, 2000))))
            .unwrap();
        let mut answers = Vec::new();
        player.receive_loaded(&mut answers);
        assert!(player.loading.is_some());
        assert!(matches!(
            answers.as_slice(),
            [Answer::Audio {
                ticket,
                result: AudioJob::WaveformReady { file, .. },
            }] if *ticket == old && file == Path::new("/s/a.wav")
        ));
        for answer in answers {
            session.answer(answer);
        }
        assert_ne!(old, *current);
        assert!(session.analysis().waveform.is_none());
        send.send(Loaded::Heartbeat).unwrap();
    }

    #[test]
    fn play_with_nothing_loaded_ends_playback_at_once() {
        let mut player = player(silent);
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
        let mut player = player(silent);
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
