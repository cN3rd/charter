//! Slowed or sped-up playback: the song's audio stretched in time as kira plays it, keeping its
//! pitch by timestretch's keylock, or letting it follow the speed like tape. The metronome and
//! note ticks are mixed in after, at their own speed and pitch. kira pulls the frames from
//! [`Stretched`] on its decoding thread, so the stretching runs ahead of playback rather than
//! before it.

use std::sync::Arc;

use charter_audio::{Clicks, Gain, Track};
use kira::Frame;
use kira::sound::streaming::Decoder;
use timestretch::{
    Parameters, PreparedSession, ProcessStatus, SessionConfig, SessionError, SourceAccess,
    StreamSession, TempoRate, Transport,
};

/// The slowest and fastest the stretcher keeps the pitch at; past them, pitch follows speed.
const SLOWEST: f64 = 0.1;
/// Fastest playback rate that the pitch-preserving stretcher supports.
const FASTEST: f64 = 2.0;
/// Frames each call to [`Decoder::decode`] makes.
const CHUNK: usize = 1024;
/// Processing stages each [`StreamSession::advance`] may run before the host checks for output.
const WORK_QUOTA: usize = 4;
/// Where the first calibration click sits in its otherwise silent source, in frames.
const CLICK_AT: usize = 4096;
/// Source frames between calibration clicks: a few more each time, so they land at different
/// places in the stretcher's hops and their mean is not one hop's.
const CLICK_SPACING: usize = 4096;
/// How many calibration clicks the lead is measured from.
const CLICKS: usize = 16;
/// How long a calibration click lasts, in frames.
const CLICK_LENGTH: usize = 256;

/// Whether stretched audio keeps its pitch or lets it follow its speed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pitch {
    /// The song sounds at its own pitch, by timestretch's keylock.
    Kept,
    /// The song's pitch rises and falls with its speed, like tape.
    FollowsSpeed,
}

/// Whether playing at `rate` times the audio's speed can keep its pitch: at any other speed than
/// its own, within what the stretcher reaches.
#[must_use]
pub(crate) fn keeps_pitch(rate: f64) -> bool {
    (rate - 1.0).abs() > 1e-9 && (SLOWEST..=FASTEST).contains(&rate)
}

/// A measured lead and the speed and sample rate used to measure it.
type CachedLead = ((u64, u32), f64);

/// Calibration measurements kept by one player across plays.
#[derive(Default)]
pub(crate) struct LeadCache {
    // ponytail: one entry per speed and sample rate played, a handful a session; bound it if
    // speeds ever become continuous.
    /// The leads measured for each speed and sample rate.
    leads: Vec<CachedLead>,
}

impl LeadCache {
    /// How far ahead of its output the keylock at `rate` and `sample_rate` sounds, measured on
    /// first use.
    fn known_lead(&mut self, rate: f64, sample_rate: u32) -> Option<f64> {
        let key = (rate.to_bits(), sample_rate);
        if let Some((_, known)) = self.leads.iter().find(|(found, _)| *found == key) {
            return Some(*known);
        }
        let measured = lead(rate, sample_rate)?;
        self.leads.push((key, measured));
        Some(measured)
    }
}

/// How far ahead of where its output says the keylock at `rate` plays, in source frames: found
/// by playing clicks through a keylock like it and hearing where they land. timestretch reports
/// its startup and seek latency, but its phase vocoder still moves a transient by an amount that
/// depends on the speed, which it does not.
fn lead(rate: f64, sample_rate: u32) -> Option<f64> {
    let starts: Vec<usize> = (0..CLICKS)
        .map(|n| {
            CLICK_AT.saturating_add(
                n.saturating_mul(CLICK_SPACING.saturating_add(n.saturating_mul(97))),
            )
        })
        .collect();
    let mut source = vec![[0.0; 2]; starts.last()?.saturating_add(CLICK_SPACING)];
    // Hard-edged bursts of 2 kHz, like a struck drum: the vocoder smears a soft onset otherwise.
    let hertz = 2000.0 / f64::from(sample_rate);
    for &start in &starts {
        for (offset, frame) in source.iter_mut().skip(start).take(CLICK_LENGTH).enumerate() {
            let at = frame_index_as_f64(offset);
            *frame = [narrow((at * hertz * std::f64::consts::TAU).sin()); 2];
        }
    }
    let mut keylock = Keylock::new(&source, sample_rate, rate, 0.0).ok()?;
    let achieved = keylock.rate;
    keylock.start(source.len(), 0.0).ok()?;
    let length = frame_index_from_f64((frame_index_as_f64(source.len()) / achieved).ceil());
    let mut out = Vec::with_capacity(length.saturating_add(CHUNK));
    while out.len() < length {
        out.extend(keylock.render(&source).ok()?);
    }
    let reach = frame_index_as_f64(CLICK_SPACING) / 2.0 / achieved;
    let leads = starts.iter().map(|&start| {
        let centre = frame_index_as_f64(start) + frame_index_as_f64(CLICK_LENGTH) / 2.0;
        let expected = centre / achieved;
        let (energy, weighted) = out
            .iter()
            .enumerate()
            .skip(frame_index_from_f64(expected - reach))
            .take(frame_index_from_f64(2.0 * reach))
            .fold((0.0, 0.0), |(energy, weighted), (at, [left, _])| {
                let power = f64::from(*left).powi(2);
                (energy + power, weighted + power * frame_index_as_f64(at))
            });
        centre - weighted / energy * achieved
    });
    // Where a transient lands wobbles with its place among the vocoder's hops; the middle of the
    // extremes keeps every one closest to the playhead.
    let (earliest, latest) = leads.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), lead| {
        (lo.min(lead), hi.max(lead))
    });
    let lead = f64::midpoint(earliest, latest);
    lead.is_finite().then_some(lead)
}

/// The song kept at its pitch by a timestretch session, started where its output sounds the
/// right source frame.
struct Keylock {
    /// The session, fed from the song's frames.
    session: StreamSession,
    /// Source frames played per output frame, as the session achieved it.
    rate: f64,
    /// How far ahead of its output the session sounds, in source frames.
    lead: f64,
    /// Silent output frames to play before the session's, when the lead reaches before the
    /// song's start.
    silence: usize,
}

impl Keylock {
    /// A session playing `frames` at `sample_rate` at `rate` times their speed, `lead` frames
    /// ahead of its output.
    fn new(
        frames: &[[f32; 2]],
        sample_rate: u32,
        rate: f64,
        lead: f64,
    ) -> Result<Self, SessionError> {
        let session = PreparedSession::new(SessionConfig {
            source_sample_rate: sample_rate,
            output_sample_rate: sample_rate,
            channels: 2,
            source_access: SourceAccess::Seekable,
            source_frames: Some(
                u64::try_from(frames.len()).map_err(|_too_long| SessionError::InvalidFormat)?,
            ),
            parameters: Parameters::keylock(TempoRate::new(rate)?),
            ..SessionConfig::default()
        })?
        .activate();
        Ok(Self {
            rate: session.applied_parameters().tempo(),
            session,
            lead,
            silence: 0,
        })
    }

    /// Carries on so the next output frame sounds source frame `from` of `length`.
    fn start(&mut self, length: usize, from: f64) -> Result<(), SessionError> {
        let feed = from - self.lead;
        self.silence = frame_index_from_f64((-feed / self.rate).round().max(0.0));
        // Nothing sounds past the end, however far ahead the keylock plays.
        let feed = if from >= frame_index_as_f64(length) {
            length
        } else {
            frame_index_from_f64(feed.round().max(0.0)).min(length)
        };
        // A seek is a paused transaction; the end of the song leaves the session stopped.
        self.session.set_transport(Transport::Paused);
        self.session
            .seek(u64::try_from(feed).map_err(|_too_long| SessionError::InvalidFormat)?)?;
        self.session.set_transport(Transport::Playing);
        Ok(())
    }

    /// The next [`CHUNK`] frames of `frames` stretched, silent past their end.
    fn render(&mut self, frames: &[[f32; 2]]) -> Result<Vec<[f32; 2]>, SessionError> {
        let quiet = self.silence.min(CHUNK);
        self.silence = self.silence.saturating_sub(quiet);
        let mut out = vec![[0.0; 2]; quiet];
        let mut block = [0.0; CHUNK * 2];
        while out.len() < CHUNK && !self.session.finished() {
            let wanted = block
                .get_mut(..CHUNK.saturating_sub(out.len()).saturating_mul(2))
                .ok_or(SessionError::InvalidState)?;
            let stamp = self.session.read_output(wanted)?;
            if stamp.frames > 0 {
                // kira takes the frames now, so they count as delivered.
                self.session.acknowledge(stamp.consumed(stamp.frames)?)?;
                out.extend(wanted.as_chunks::<2>().0.iter().take(stamp.frames));
                continue;
            }
            match self.session.advance(WORK_QUOTA).status {
                ProcessStatus::NeedSource => {
                    let request = self
                        .session
                        .source_request()
                        .ok_or(SessionError::InvalidState)?;
                    let start = usize::try_from(request.start_frame)
                        .map_err(|_too_long| SessionError::InvalidFormat)?;
                    let source = start
                        .checked_add(request.frames)
                        .and_then(|end| frames.get(start..end))
                        .ok_or(SessionError::InvalidFormat)?;
                    self.session.supply(request, source.as_flattened())?;
                }
                ProcessStatus::NeedAcknowledgement => {
                    while self.session.next_applied().is_some() {}
                }
                ProcessStatus::Fault => {
                    return Err(self.session.fault().unwrap_or(SessionError::InvalidState));
                }
                ProcessStatus::Paused => return Err(SessionError::InvalidState),
                ProcessStatus::Priming
                | ProcessStatus::Progress
                | ProcessStatus::NeedOutput
                | ProcessStatus::Rendered
                | ProcessStatus::Finished => {}
            }
        }
        out.resize(CHUNK, [0.0; 2]);
        Ok(out)
    }
}

/// How the song is played at its speed.
enum Voice {
    /// At its own pitch, through timestretch.
    Keylock(Box<Keylock>),
    /// Read straight off the source at the speed, so pitch follows it.
    Tape,
}

/// A track played at `rate` times its speed, as frames of the stretched audio: frame `n` sounds
/// source frame `n * rate`, with any clicks mixed in at their own speed.
pub(crate) struct Stretched {
    /// The song's audio.
    track: Arc<Track>,
    /// Source frames played per output frame.
    rate: f64,
    /// How the song is played at that speed.
    voice: Voice,
    /// The metronome and note ticks, placed in output frames.
    clicks: Clicks,
    /// The song's gain under the clicks.
    music: f32,
    /// The output frame the next decoded frame is.
    heard: usize,
}

impl Stretched {
    /// `track` at `rate` times its speed with `pitch`, from its start, unless timestretch cannot
    /// play it; a keylock's lead is measured once a player and kept in `cache`.
    pub(crate) fn new(
        track: Arc<Track>,
        rate: f64,
        pitch: Pitch,
        cache: &mut LeadCache,
    ) -> Result<Self, SessionError> {
        let (rate, voice) = match pitch {
            Pitch::Kept => {
                let lead = cache
                    .known_lead(rate, track.rate().get())
                    .ok_or(SessionError::InvalidState)?;
                let mut keylock = Keylock::new(track.frames(), track.rate().get(), rate, lead)?;
                keylock.start(track.frames().len(), 0.0)?;
                (keylock.rate, Voice::Keylock(Box::new(keylock)))
            }
            Pitch::FollowsSpeed if rate > 0.0 && rate.is_finite() => (rate, Voice::Tape),
            Pitch::FollowsSpeed => return Err(SessionError::InvalidParameter),
        };
        Ok(Self {
            track,
            rate,
            voice,
            clicks: Clicks::default(),
            music: 1.0,
            heard: 0,
        })
    }

    /// Source frames played per output frame: for a keylock, the requested rate as timestretch
    /// quantized it.
    pub(crate) const fn rate(&self) -> f64 {
        self.rate
    }

    /// The same, with `clicks` placed for its speed mixed over the song at `music`.
    #[must_use]
    pub(crate) fn with_clicks(self, clicks: Clicks, music: Gain) -> Self {
        Self {
            clicks,
            music: music.amplitude(),
            ..self
        }
    }

    /// The next [`CHUNK`] frames read straight off the source, between its frames linearly.
    // ponytail: linear interpolation aliases when sped up, as kira's own playback rate does; a
    // windowed sinc if tape above full speed sounds harsh.
    fn tape(&self) -> Vec<[f32; 2]> {
        let frames = self.track.frames();
        (self.heard..self.heard.saturating_add(CHUNK))
            .map(|at| {
                let source = frame_index_as_f64(at) * self.rate;
                let index = frame_index_from_f64(source);
                let after = narrow(source - source.floor());
                match (frames.get(index), frames.get(index.saturating_add(1))) {
                    (Some(&[left, right]), next) => {
                        let [next_left, next_right] = next.copied().unwrap_or([0.0; 2]);
                        [
                            left + (next_left - left) * after,
                            right + (next_right - right) * after,
                        ]
                    }
                    (None, _) => [0.0; 2],
                }
            })
            .collect()
    }
}

impl Decoder for Stretched {
    type Error = SessionError;

    fn sample_rate(&self) -> u32 {
        self.track.rate().get()
    }

    fn num_frames(&self) -> usize {
        let source = frame_index_as_f64(self.track.frames().len());
        frame_index_from_f64((source / self.rate).round())
    }

    fn decode(&mut self) -> Result<Vec<Frame>, SessionError> {
        let mut frames = match &mut self.voice {
            Voice::Keylock(keylock) => keylock.render(self.track.frames())?,
            Voice::Tape => self.tape(),
        };
        for [left, right] in &mut frames {
            *left *= self.music;
            *right *= self.music;
        }
        self.clicks.mix_into(&mut frames, self.heard);
        self.heard = self.heard.saturating_add(frames.len());
        Ok(frames
            .into_iter()
            .map(|[left, right]| Frame { left, right })
            .collect())
    }

    fn seek(&mut self, index: usize) -> Result<usize, SessionError> {
        if let Voice::Keylock(keylock) = &mut self.voice {
            let length = self.track.frames().len();
            let from = (frame_index_as_f64(index) * self.rate).min(frame_index_as_f64(length));
            keylock.start(length, from)?;
        }
        self.heard = index;
        Ok(index)
    }
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "the audio frame index is approximate when converted to seconds"
)]
/// Converts a source frame index to floating point for rate scaling.
const fn frame_index_as_f64(index: usize) -> f64 {
    index as f64
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a calculated frame index is clamped to the source length"
)]
/// Truncates a nonnegative calculated frame index to an array offset.
const fn frame_index_from_f64(index: f64) -> usize {
    index as usize
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a click's samples and an interpolation weight are between -1 and 1"
)]
/// A sample as the stretcher and kira take it.
const fn narrow(sample: f64) -> f32 {
    sample as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    fn playing(track: Arc<Track>, rate: f64, pitch: Pitch) -> Option<Stretched> {
        Stretched::new(track, rate, pitch, &mut LeadCache::default()).ok()
    }

    /// `seconds` of a sine at `hertz`, silent for the first `quiet` seconds.
    fn tone(hertz: f64, seconds: f64, quiet: f64) -> Arc<Track> {
        let frames = u32::try_from(frame_index_from_f64(seconds * f64::from(RATE))).unwrap();
        let samples = (0..frames).map(|n| {
            let t = f64::from(n) / f64::from(RATE);
            let sample = if t < quiet {
                0.0
            } else {
                sample_as_f32(0.5 * (std::f64::consts::TAU * hertz * t).sin())
            };
            [sample; 2]
        });
        Arc::new(Track::from_frames(RATE, samples.collect()))
    }

    fn decoded(stretched: &mut Stretched, frames: usize) -> Vec<f32> {
        let mut left = Vec::new();
        while left.len() < frames {
            left.extend(stretched.decode().unwrap().iter().map(|frame| frame.left));
        }
        left.truncate(frames);
        left
    }

    /// How often a second `samples` cross zero going up.
    fn hertz(samples: &[f32]) -> f64 {
        let rising = samples
            .windows(2)
            .filter(|pair| matches!(pair, [a, b] if *a < 0.0 && *b >= 0.0))
            .count();

        frame_index_as_f64(rising) * f64::from(RATE) / frame_index_as_f64(samples.len())
    }

    #[expect(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        reason = "test waveform fits f32"
    )]
    fn sample_as_f32(sample: f64) -> f32 {
        sample as f32
    }

    #[test]
    fn pitch_is_kept_between_a_tenth_and_twice_the_speed_but_not_at_its_own() {
        assert!(keeps_pitch(0.5) && keeps_pitch(0.25) && keeps_pitch(0.1) && keeps_pitch(2.0));
        assert!(!keeps_pitch(1.0) && !keeps_pitch(0.05) && !keeps_pitch(4.0));
    }

    #[test]
    fn a_players_measured_lead_is_reused_on_the_next_play() {
        let mut cache = LeadCache::default();
        let first = cache.known_lead(0.5, RATE).unwrap();
        assert_eq!(cache.leads.len(), 1);
        assert_eq!(cache.known_lead(0.5, RATE), Some(first));
        assert_eq!(cache.leads.len(), 1);
    }

    #[test]
    fn stretched_audio_keeps_the_source_sample_rate() {
        let stretched = playing(tone(440.0, 0.1, 0.0), 0.5, Pitch::Kept).unwrap();
        assert_eq!(stretched.sample_rate(), RATE);
    }

    #[test]
    fn half_speed_lasts_twice_as_long_at_the_same_pitch() {
        let mut stretched = playing(tone(440.0, 3.0, 0.0), 0.5, Pitch::Kept).unwrap();
        assert_eq!(stretched.num_frames(), 6 * 44_100);
        let samples = decoded(&mut stretched, 4 * 44_100);
        let middle = &samples[44_100..3 * 44_100];
        let heard = hertz(middle);
        assert!((heard - 440.0).abs() < 5.0, "{heard} Hz");
    }

    #[test]
    fn a_seek_plays_on_from_the_source_frame_its_frame_sounds() {
        // Silent for 2 s, then a tone: at half speed, frame 5 s sounds the tone at 2.5 s.
        let mut stretched = playing(tone(440.0, 4.0, 2.0), 0.5, Pitch::Kept).unwrap();
        let quiet = decoded(&mut stretched, 44_100);
        assert!(quiet.iter().all(|sample| sample.abs() < 1e-3));
        assert_eq!(stretched.seek(5 * 44_100).unwrap(), 5 * 44_100);
        let samples = decoded(&mut stretched, 44_100);
        let loud = &samples[22_050..];
        assert!(loud.iter().any(|sample| sample.abs() > 0.1));
        let heard = hertz(loud);
        assert!((heard - 440.0).abs() < 10.0, "{heard} Hz");
    }

    #[test]
    fn seeking_to_or_past_the_end_does_not_replay_the_source() {
        let mut stretched = playing(tone(440.0, 1.0, 0.0), 0.5, Pitch::Kept).unwrap();
        assert_eq!(stretched.seek(stretched.num_frames()).unwrap(), 88_200);
        assert!(
            decoded(&mut stretched, CHUNK)
                .iter()
                .all(|sample| sample.abs() < 1e-3)
        );
        assert_eq!(stretched.seek(usize::MAX).unwrap(), usize::MAX);
        assert!(
            decoded(&mut stretched, CHUNK)
                .iter()
                .all(|sample| sample.abs() < 1e-3)
        );
    }

    #[test]
    fn seeking_back_after_eof_resumes_source_audio() {
        let mut stretched = playing(tone(440.0, 3.0, 0.0), 0.5, Pitch::Kept).unwrap();
        let until = stretched.num_frames() + CHUNK * 2;
        drop(decoded(&mut stretched, until));
        stretched.seek(2 * 44_100).unwrap();
        let resumed = decoded(&mut stretched, 44_100);
        assert!(
            resumed[22_050..].iter().any(|sample| sample.abs() > 0.1),
            "seeking back from EOF must restart the source feed"
        );
    }

    #[test]
    fn the_extreme_pitch_preserving_rates_keep_the_tone_and_expected_length() {
        // timestretch quantizes the speed, so the length follows the speed it achieved.
        for (rate, length) in [(SLOWEST, 1_320_933), (0.25, 529_200), (FASTEST, 66_150)] {
            let mut stretched = playing(tone(440.0, 3.0, 0.0), rate, Pitch::Kept).unwrap();
            assert_eq!(stretched.num_frames(), length);
            let samples = decoded(&mut stretched, 44_100);
            let middle = &samples[22_050..];
            let heard = hertz(middle);
            assert!((heard - 440.0).abs() < 15.0, "{rate}: {heard} Hz");
        }
    }

    /// Four seconds of short 2 kHz clicks every half second, and where each is centred.
    fn click_track() -> (Arc<Track>, Vec<f64>) {
        let seconds = 4.0;
        let frames = frame_index_from_f64(seconds * f64::from(RATE));
        let mut samples = vec![[0.0_f32; 2]; frames];
        let mut clicks = Vec::new();
        let mut t = 0.25;
        while t < seconds - 0.5 {
            let start = frame_index_from_f64(t * f64::from(RATE));
            for (k, frame) in samples.iter_mut().skip(start).take(220).enumerate() {
                let v = sample_as_f32(
                    0.8 * (std::f64::consts::TAU * 2000.0 * frame_index_as_f64(k)
                        / f64::from(RATE))
                    .sin(),
                );
                *frame = [v; 2];
            }
            clicks.push(t + 110.0 / f64::from(RATE));
            t += 0.5;
        }
        (Arc::new(Track::from_frames(RATE, samples)), clicks)
    }

    /// How far from where it is in the source each of `clicks` sounds in `out`, played at `rate`
    /// from source second `from`, in milliseconds of the source: the centre of its energy.
    fn centroids(out: &[f32], rate: f64, clicks: &[f64], from: f64) -> Vec<f64> {
        clicks
            .iter()
            .filter(|c| **c >= from + 0.05)
            .map(|c| {
                let centre = (c - from) / rate * f64::from(RATE);
                let half = 0.2 / rate * f64::from(RATE);
                let lo = frame_index_from_f64((centre - half).max(0.0));
                let hi = frame_index_from_f64(centre + half).min(out.len());
                let (mut e, mut te) = (0.0, 0.0);
                for (n, sample) in out.iter().enumerate().take(hi).skip(lo) {
                    let v = f64::from(*sample).powi(2);
                    e += v;
                    te += v * frame_index_as_f64(n);
                }
                ((te / e) / f64::from(RATE) * rate + from - c) * 1000.0
            })
            .collect()
    }

    #[test]
    fn song_clicks_sound_where_the_playhead_says_at_every_stretched_speed() {
        let (track, clicks) = click_track();
        let speeds = [0.1, 0.25, 1.0 / 3.0, 0.4, 0.5, 0.75, 1.5, 2.0]
            .map(|rate| (rate, Pitch::Kept))
            .into_iter()
            .chain([0.1, 0.3, 0.8, 3.0].map(|rate| (rate, Pitch::FollowsSpeed)));
        for (requested, pitch) in speeds {
            for from in [0.0, 1.3] {
                let mut stretched = playing(Arc::clone(&track), requested, pitch).unwrap();
                // The speed timestretch achieved, which the player places the playhead by.
                let rate = stretched.rate();
                let start = frame_index_from_f64((from / rate * f64::from(RATE)).round());
                assert_eq!(stretched.seek(start).unwrap(), start);
                let until = 3.4;
                let frames = frame_index_from_f64((until - from) / rate * f64::from(RATE));
                let out = decoded(&mut stretched, frames);
                let heard: Vec<f64> = clicks
                    .iter()
                    .copied()
                    .filter(|c| *c < until - 0.3)
                    .collect();
                let played_from = frame_index_as_f64(start) * rate / f64::from(RATE);
                let off = centroids(&out, rate, &heard, played_from);
                assert!(off.len() >= 3, "{rate} from {from}: {off:?}");
                assert!(
                    off.iter().all(|ms| ms.abs() < 2.0),
                    "{rate} from {from}: {off:?}"
                );
            }
        }
    }

    #[test]
    fn clicks_play_at_their_own_speed_over_stretched_audio() {
        use charter_audio::{Kit, Tone, Volumes};
        let silent = Arc::new(Track::from_frames(RATE, vec![[0.0; 2]; 3 * 44_100]));
        let tone = Tone::Beat(Kit::ToneGate);
        let sound = charter_audio::render(tone, RATE);
        for (rate, pitch) in [
            (0.25, Pitch::Kept),
            (0.3, Pitch::FollowsSpeed),
            (1.5, Pitch::Kept),
        ] {
            let clicks = Clicks::new(&[(1.0, tone)], Volumes::default(), RATE, rate);
            let mut stretched = playing(Arc::clone(&silent), rate, pitch)
                .unwrap()
                .with_clicks(clicks, Gain::default());
            let at = frame_index_from_f64((1.0 / rate * f64::from(RATE)).round());
            // From partway in, so the click is placed by where the seek lands.
            let from = at.div_euclid(2);
            assert_eq!(stretched.seek(from).unwrap(), from);
            let mut heard: Vec<[f32; 2]> = Vec::new();
            while heard.len() < at - from + sound.len() {
                heard.extend(
                    stretched
                        .decode()
                        .unwrap()
                        .iter()
                        .map(|f| [f.left, f.right]),
                );
            }
            let click = &heard[at - from..at - from + sound.len()];
            assert!(
                click
                    .iter()
                    .zip(&sound)
                    .all(|(got, want)| (got[0] - want[0]).abs() < 1e-4),
                "{rate} {pitch:?}"
            );
            assert!(
                heard[..at - from].iter().all(|f| f[0].abs() < 1e-4),
                "{rate} {pitch:?}"
            );
        }
    }
}
