//! Playback speed, regions and file-associated results without audio devices or drawing.

use std::path::Path;

use charter_core::{
    LayerView, Measure, NoteValue, Position, ResolvedTime, Tick, TicksPerBeat, Timing, Valid,
};

use crate::timing_search::{Finding, TimingSearch, Tracker};

/// Load state of the song's chosen audio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioState {
    /// No audio file is available.
    Missing,
    /// File is being loaded.
    Loading,
    /// Audio ready to play.
    Ready,
    /// Audio failed to load.
    Failed,
}

/// The status shown for audio and an automatic timing search.
#[must_use]
#[expect(
    clippy::non_ascii_literal,
    reason = "the running-analysis status uses a typographic ellipsis"
)]
pub fn audio_state(search: &TimingSearch, audio: AudioState) -> String {
    match search.phase() {
        Finding::Downloading(share) => {
            let name = match search.tracker() {
                Tracker::BeatThis => "Beat This!",
                Tracker::Mapperatorinator => "Mapperatorinator",
            };
            format!(
                "Downloading the {name} weights, {:.0}% (Shift+Esc to stop waiting)",
                share * 100.0
            )
        }

        Finding::Running(None) => "Finding the timing… (Shift+Esc to stop waiting)".to_owned(),
        Finding::Running(Some(share)) => format!(
            "Finding the timing, {:.0}% (Shift+Esc to stop waiting)",
            share * 100.0
        ),
        Finding::Idle | Finding::Asking | Finding::NoGpu | Finding::Review => match audio {
            AudioState::Missing => "No audio",
            AudioState::Loading => "Audio loading",
            AudioState::Ready => "Audio ready",
            AudioState::Failed => "Audio failed",
        }
        .to_owned(),
    }
}

/// Kind of scheduled click, independent of its rendered sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// Note head, pitched in cents.
    Note(i16),
    /// First beat of a measure.
    Downbeat,
    /// Other beat of a measure.
    Beat,
    /// Grid subdivision.
    Sub,
}

/// Metronome lines of a measure at a selected whole-note division.
#[must_use]
pub fn grid_lines(
    measure: &Measure,
    ticks_per_beat: TicksPerBeat,
    divisions: NoteValue,
) -> Vec<(Tick, Click)> {
    let Some(step) = ticks_per_beat.note_length(divisions) else {
        return vec![(measure.start, Click::Downbeat)];
    };
    let beat = i64::from(u16::from(ticks_per_beat));
    let (start, step) = (i64::from(measure.start), i64::from(u32::from(step)));
    let length = i64::from(u32::from(measure.length));
    (0..=length.div_euclid(step.max(1)))
        .map(|index| index.saturating_mul(step))
        .take_while(|offset| *offset < length)
        .filter_map(|offset| {
            let tick = Tick::new(i32::try_from(start.checked_add(offset)?).ok()?);
            let line = if offset == 0 {
                Click::Downbeat
            } else if offset.rem_euclid(beat) == 0 {
                Click::Beat
            } else {
                Click::Sub
            };
            Some((tick, line))
        })
        .collect()
}

/// Schedule note heads and grid clicks in audio time, ordered for the mixer.
#[must_use]
pub fn clicks(
    song: &crate::Song,
    notes: bool,
    tuned: bool,
    grid: impl IntoIterator<Item = (ResolvedTime, Click)>,
    (from, until): (f64, f64),
) -> Vec<(f64, Click)> {
    let mut out = Vec::new();
    if notes && let Some(chart) = song.chart() {
        let lanes = chart.lanes.map_or(0, u16::from);
        out.extend(
            chart
                .objects()
                .filter(|object| song.layer_look(object).0 == LayerView::Shown)
                .map(|object| {
                    let cents = if tuned {
                        lane_cents(object.position, lanes)
                    } else {
                        0
                    };
                    (
                        song.timing().time_at(object.tick).seconds(),
                        Click::Note(cents),
                    )
                })
                .filter(|(at, _)| (from..=until).contains(at)),
        );
    }
    out.extend(
        grid.into_iter()
            .map(|(at, kind)| (at.seconds(), kind))
            .filter(|(at, _)| (from..=until).contains(at)),
    );
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// A tuned note's offset from the middle of the chart, in cents.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the rounded offset is clamped within one octave, well inside i16"
)]
fn lane_cents(position: Position, lanes: u16) -> i16 {
    let Position::Lane { index, width } = position else {
        return 0;
    };
    let Some(gaps) = lanes.checked_sub(1).filter(|gaps| *gaps > 0) else {
        return 0;
    };
    let step = (1200.0 / f64::from(gaps)).min(200.0);
    let at = f64::from(u16::from(index)) + (f64::from(u16::from(width)) - 1.0) / 2.0;
    let cents = ((at - f64::from(gaps) / 2.0) * step)
        .round()
        .clamp(-1200.0, 1200.0);
    cents as i16
}

/// Playback speed as a factor of the audio's own speed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rate(f64);

impl Default for Rate {
    fn default() -> Self {
        Self(1.0)
    }
}

impl Rate {
    /// Lowest allowed speed.
    pub const SLOWEST: f64 = 0.1;
    /// Highest allowed speed.
    pub const FASTEST: f64 = 4.0;

    /// Choose a speed rounded to the nearest whole percent.
    #[must_use]
    pub fn of(factor: f64) -> Self {
        let percent = (factor * 100.0).round() / 100.0;
        Self(percent.clamp(Self::SLOWEST, Self::FASTEST))
    }

    /// Step the current speed by a factor.
    #[must_use]
    pub fn by(self, step: f64) -> Self {
        Self::of(self.0 + step)
    }

    /// Speed factor.
    #[must_use]
    pub const fn factor(self) -> f64 {
        self.0
    }

    /// Rounded speed percentage.
    #[must_use]
    pub fn percent(self) -> f64 {
        (self.0 * 100.0).round()
    }
}

/// A nonempty interval of audio time to repeat.
///
/// ```
/// # use charter_core::ResolvedTime;
/// # use charter_editor::playback::LoopRegion;
/// let start = ResolvedTime::from_seconds(1.0).unwrap();
/// let end = ResolvedTime::from_seconds(2.0).unwrap();
/// assert_eq!(LoopRegion::new(start, end).unwrap().end(), end);
/// ```
///
/// A region cannot be made without checking its order:
///
/// ```compile_fail
/// # use charter_core::ResolvedTime;
/// # use charter_editor::playback::LoopRegion;
/// let at = ResolvedTime::from_seconds(1.0).unwrap();
/// let _ = LoopRegion { start: at, end: at };
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoopRegion {
    /// First audio moment.
    start: ResolvedTime,
    /// Moment after the loop.
    end: ResolvedTime,
}

impl LoopRegion {
    /// Construct an interval with positive length.
    #[must_use]
    pub fn new(start: ResolvedTime, end: ResolvedTime) -> Option<Self> {
        (start < end).then_some(Self { start, end })
    }

    /// First moment.
    #[must_use]
    pub const fn start(self) -> ResolvedTime {
        self.start
    }

    /// Moment after the loop.
    #[must_use]
    pub const fn end(self) -> ResolvedTime {
        self.end
    }
}

/// What the audio is playing for, retained when it is restarted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// Play from and follow the cursor.
    Cursor,
    /// Play from the cursor with the metronome.
    Audition,
    /// Play an interval without moving the cursor.
    Snippet {
        /// Where playback starts.
        from: ResolvedTime,
        /// Where playback stops.
        until: ResolvedTime,
    },
    /// Repeat the interval between two song ticks.
    Loop(Tick, Tick),
}

impl Mode {
    /// The interval to repeat, if this is a nonempty loop.
    #[must_use]
    pub fn loop_region(self, timing: Valid<'_, Timing>) -> Option<LoopRegion> {
        let Self::Loop(first, last) = self else {
            return None;
        };
        LoopRegion::new(timing.time_at(first), timing.time_at(last))
    }

    /// Where playback restarts after a settings change.
    #[must_use]
    pub fn replay_at(self, timing: Valid<'_, Timing>, cursor: Tick) -> ResolvedTime {
        match self {
            Self::Loop(first, _) => timing.time_at(first),
            Self::Snippet { from, .. } => from,
            Self::Cursor | Self::Audition => timing.time_at(cursor),
        }
    }

    /// Whether this mode needs its own metronome.
    #[must_use]
    pub const fn metronome(self) -> bool {
        matches!(self, Self::Audition | Self::Loop(..))
    }

    /// Whether playback reached the end of a snippet.
    #[must_use]
    pub fn snippet_ended(self, at: ResolvedTime) -> bool {
        matches!(self, Self::Snippet { until, .. } if at >= until)
    }
}

/// Playback state that does not depend on any audio backend or user interface.
#[derive(Debug)]
pub struct Playback<Audio, Mixed, Sounds> {
    /// Normal rate while the alternate is playing.
    pub usual_rate: Option<Rate>,
    /// Momentary metronome mute.
    pub muted: bool,
    /// Settings baked into the playback.
    pub played: Option<Mixed>,
    /// Host loading status.
    pub audio: Option<Audio>,
    /// Purpose of current playback.
    pub playing: Option<Mode>,
    /// Current speed.
    pub rate: Rate,
    /// Whether the last play request preserved pitch.
    pub played_pitch: bool,
    /// Sounds baked into the play request.
    pub played_sounds: Option<Sounds>,
}

impl<Audio, Mixed, Sounds> Default for Playback<Audio, Mixed, Sounds> {
    fn default() -> Self {
        Self {
            usual_rate: None,
            muted: false,
            played: None,
            audio: None,
            playing: None,
            rate: Rate::default(),
            played_pitch: false,
            played_sounds: None,
        }
    }
}

impl<Audio, Mixed, Sounds> Playback<Audio, Mixed, Sounds> {
    /// Switch between the alternate speed and the previously selected normal speed.
    pub fn toggle_rate(&mut self, alternate: Rate) -> Rate {
        let next = self.usual_rate.take().unwrap_or_else(|| {
            self.usual_rate = Some(self.rate);
            alternate
        });
        self.rate = next;
        next
    }

    /// Drop a host result and stop playing when it belongs to another file.
    pub fn forget_stale(&mut self, wanted: Option<&Path>, reported: Option<&Path>) -> bool {
        if reported.is_some() && reported != wanted {
            self.audio = None;
            return self.playing.take().is_some();
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Song, demo};

    #[test]
    fn rate_toggles_back_to_the_current_speed_after_alternate() {
        let mut playback = Playback::<(), (), ()> {
            rate: Rate::of(0.7),
            ..Playback::default()
        };
        assert_eq!(playback.toggle_rate(Rate::of(0.5)).factor(), 0.5);
        assert_eq!(playback.toggle_rate(Rate::of(0.6)).factor(), 0.7);
    }

    #[test]
    fn stale_file_stops_playback_but_an_unreported_file_does_not() {
        let mut playback = Playback::<(), (), ()> {
            playing: Some(Mode::Cursor),
            audio: Some(()),
            ..Playback::default()
        };
        assert!(!playback.forget_stale(None, None));
        assert!(playback.forget_stale(Some(Path::new("new")), Some(Path::new("old"))));
        assert!(playback.playing.is_none());
        assert!(playback.audio.is_none());
    }

    #[test]
    fn search_status_takes_priority_over_audio_load_status() {
        let mut search = TimingSearch::default();
        assert_eq!(audio_state(&search, AudioState::Ready), "Audio ready");
        search.start(
            Path::new("song.ogg").to_path_buf(),
            TicksPerBeat::default(),
            Tracker::BeatThis,
        );
        assert_eq!(
            audio_state(&search, AudioState::Failed),
            "Finding the timing\u{2026} (Shift+Esc to stop waiting)"
        );
    }

    #[test]
    fn clicks_sort_notes_and_grid_lines_and_filter_out_of_range() {
        let song = Song::new(demo::song(), &[]);
        let at = ResolvedTime::from_seconds(1.0).unwrap();
        let early = ResolvedTime::from_seconds(0.5).unwrap();
        assert_eq!(
            clicks(
                &song,
                false,
                false,
                [(at, Click::Beat), (early, Click::Downbeat)],
                (0.5, 1.0)
            ),
            [(0.5, Click::Downbeat), (1.0, Click::Beat)]
        );
        assert_eq!(
            clicks(&song, false, false, [(at, Click::Beat)], (0.0, 0.5)),
            []
        );
    }

    #[test]
    fn tuned_lanes_step_from_the_middle_and_span_at_most_an_octave() {
        let at = |index: u16, width: u16, lanes: u16| {
            let position = Position::Lane {
                index: charter_core::LaneIndex::new(index),
                width: charter_core::LaneCount::new(width).unwrap(),
            };
            lane_cents(position, lanes)
        };
        let row = |lanes: u16| {
            (0..lanes)
                .map(|lane| at(lane, 1, lanes))
                .collect::<Vec<_>>()
        };
        assert_eq!(row(1), [0]);
        assert_eq!(row(3), [-200, 0, 200]);
        assert_eq!(row(4), [-300, -100, 100, 300]);
        let wide = row(13);
        assert_eq!(
            (wide.first(), wide.get(6), wide.last()),
            (Some(&-600), Some(&0), Some(&600))
        );
        assert_eq!(at(0, 2, 4), -200);
    }

    #[test]
    fn loop_region_and_replay_follow_song_ticks() {
        let song = Song::new(demo::song(), &[]);
        let timing = song.timing();
        let first = Tick::new(0);
        let second = Tick::new(960);
        let mode = Mode::Loop(first, second);
        assert_eq!(
            mode.loop_region(timing).unwrap().start(),
            timing.time_at(first)
        );
        assert_eq!(mode.replay_at(timing, second), timing.time_at(first));
        assert_eq!(Mode::Loop(second, first).loop_region(timing), None);
    }
}
