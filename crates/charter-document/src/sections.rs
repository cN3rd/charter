//! Timing from sections: stretches of constant tempo each starting at a moment of the audio, as
//! osu!'s red lines are written and as a tempo map estimated from a song's beats comes out. The
//! first section's start is tick 0, and each later one sits where the section before puts its
//! start, one beat at a time, rounded to the nearest tick. Every section starts at its own moment
//! and keeps its own tempo.

use std::num::NonZeroU16;

use crate::document::{Anchor, Timing, TimingEvent, TimingKind};
use crate::properties::Extensions;
use crate::unit::{
    BeatLength, Bpm, Origin, ResolvedTime, Tick, TickOffset, TicksPerBeat, TimeSignature,
};

/// A stretch of constant tempo from `start` into the audio, a beat of `beat` seconds,
/// `meter` beats to a bar starting on its first beat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    /// Starting moment in the audio.
    pub start: ResolvedTime,
    /// Duration of one beat in seconds.
    pub beat: BeatLength,
    /// Beats per bar from this section's start.
    pub meter: NonZeroU16,
}

/// Sections on charter's grid: the timing they make, the sections kept with the tick each
/// starts on, and how many fell on the tick of a later one and gave way to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Sectioned {
    /// Pinned beats and meter changes produced from the sections.
    pub timing: Timing,
    /// Sections retained, paired with their computed starting ticks.
    pub kept: Vec<(Tick, Section)>,
    /// Number of sections displaced by another on the same tick.
    pub merged: usize,
}

/// A section could not be converted to chart timing.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SectionError {
    /// No sections were supplied.
    #[error("there is no section to start the tempo")]
    Empty,
    /// A time, tick or tempo falls outside the representable range.
    #[error("{0}")]
    OutOfRange(String),
}

/// The timing `sections` make at `ticks_per_beat`.
///
/// That is an anchor at each section's start and the last one's tempo after it, with a time
/// signature wherever a section changes the meter or starts partway through a bar, since each
/// section starts a bar of its own.
///
/// # Errors
///
/// Returns [`SectionError::Empty`] without sections, and [`SectionError::OutOfRange`] for a
/// start, tick or tempo the format cannot hold.
pub fn sectioned(
    sections: &[Section],
    ticks_per_beat: TicksPerBeat,
) -> Result<Sectioned, SectionError> {
    let per_beat = f64::from(u16::from(ticks_per_beat));
    let mut sorted = sections.to_vec();
    sorted.sort_by(|a, b| a.start.seconds().total_cmp(&b.start.seconds()));
    let mut kept: Vec<(Tick, Section)> = Vec::new();
    let mut merged = 0_usize;
    for section in sorted {
        let Some(&(tick, last)) = kept.last() else {
            kept.push((Tick::new(0), section));
            continue;
        };
        let beats = (section.start.seconds() - last.start.seconds()) / last.beat.seconds();
        let next_tick = tick_after(tick, (beats * per_beat).round())
            .ok_or_else(|| out_of_range("a section's tick"))?;
        // Two sections on one tick: the later one is the one that plays.
        if next_tick == tick {
            merged = merged.saturating_add(1);
            kept.pop();
        }
        kept.push((next_tick, section));
    }
    let mut tempo = None;
    let mut anchors = Vec::with_capacity(kept.len());
    let mut events = Vec::new();
    let four = const { NonZeroU16::new(4).expect("four is nonzero") };
    let (mut measure_from, mut meter) = (0, four);
    let resolution_ticks = i64::from(ticks_per_beat.get());
    for &(tick, section) in &kept {
        tempo = Some(bpm(section.beat)?);
        anchors.push(Anchor {
            tick,
            seconds: Origin::nearest(section.start.seconds())
                .ok()
                .ok_or_else(|| out_of_range(format!("{} s", section.start.seconds())))?,
        });
        let measure = std::num::NonZeroI64::from(meter)
            .get()
            .saturating_mul(resolution_ticks);
        let at = i64::from(tick);
        let mid_measure = at.saturating_sub(measure_from).rem_euclid(measure) != 0;
        if section.meter != meter || mid_measure {
            let signature = TimeSignature {
                numerator: section.meter,
                denominator: four,
            };
            events.push(TimingEvent {
                tick,
                kind: TimingKind::TimeSignature(signature),
                ext: Extensions::new(),
            });
            (measure_from, meter) = (at, section.meter);
        }
    }
    Ok(Sectioned {
        timing: Timing {
            anchors,
            tempo: tempo.ok_or(SectionError::Empty)?,
            events,
        },
        kept,
        merged,
    })
}

/// The tick `distance` whole ticks after `tick`, when it is one.
fn tick_after(tick: Tick, distance: f64) -> Option<Tick> {
    let within = distance.is_finite()
        && distance >= f64::from(i32::MIN) * 2.0
        && distance <= f64::from(i32::MAX) * 2.0;
    within
        .then(|| tick.checked_offset(TickOffset::new(rounded_tick(distance))))
        .flatten()
}

/// The tempo of `beat`, to six places.
fn bpm(beat: BeatLength) -> Result<Bpm, SectionError> {
    Bpm::nearest(beat.bpm())
        .ok()
        .ok_or_else(|| out_of_range(format!("a beat of {} s is no tempo", beat.seconds())))
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the caller checked the value is a finite whole number of ticks within twice the i32 range"
)]
/// A whole number of ticks the caller has bounded, as an integer.
const fn rounded_tick(value: f64) -> i64 {
    value as i64
}

/// Section error naming the value that cannot fit the chart format.
fn out_of_range(what: impl std::fmt::Display) -> SectionError {
    SectionError::OutOfRange(format!("{what} is out of range"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unit::TicksPerBeat;

    fn section(seconds: f64, bpm: f64, meter: u16) -> Section {
        Section {
            start: ResolvedTime::from_seconds(seconds).unwrap(),
            beat: BeatLength::from_bpm(bpm).unwrap(),
            meter: NonZeroU16::new(meter).unwrap(),
        }
    }

    fn anchors(sectioned: &Sectioned) -> Vec<(i32, f64)> {
        sectioned
            .timing
            .anchors
            .iter()
            .map(|anchor| (anchor.tick.get(), f64::from(anchor.seconds)))
            .collect()
    }

    #[test]
    fn a_section_pairs_an_audio_moment_with_a_positive_beat_length() {
        let section = Section {
            start: ResolvedTime::from_seconds(-0.5).unwrap(),
            beat: BeatLength::from_millis(500.0).unwrap(),
            meter: NonZeroU16::new(4).unwrap(),
        };
        let made = sectioned(&[section], TicksPerBeat::default()).unwrap();
        assert_eq!(made.kept, [(Tick::new(0), section)]);
        assert_eq!(anchors(&made), [(0, -0.5)]);
        assert_eq!(made.timing.tempo, Bpm::try_from(120.0).unwrap());
    }

    #[test]
    fn each_section_starts_at_its_moment_where_the_one_before_puts_it() {
        // A bar at 120 BPM, then 150 from two seconds in, given out of order.
        let made = sectioned(
            &[section(2.0, 150.0, 4), section(0.0, 120.0, 4)],
            TicksPerBeat::default(),
        )
        .unwrap();
        assert_eq!(anchors(&made), [(0, 0.0), (3840, 2.0)]);
        let kept_ticks: Vec<Tick> = made.kept.iter().map(|(tick, _)| *tick).collect();
        assert_eq!(kept_ticks, [Tick::new(0), Tick::new(3840)]);
        assert_eq!(made.timing.tempo, Bpm::try_from(150.0).unwrap());
        assert!(made.timing.events.is_empty());
        assert_eq!(made.merged, 0);
    }

    #[test]
    fn a_section_starting_mid_bar_or_in_another_meter_restarts_the_bars() {
        // Three beats in, so partway through a bar of 4/4, then a bar of 3/4.
        let made = sectioned(
            &[
                section(0.0, 60.0, 4),
                section(3.0, 60.0, 4),
                section(7.0, 60.0, 3),
            ],
            TicksPerBeat::default(),
        )
        .unwrap();
        let ticks: Vec<_> = made.timing.events.iter().map(|event| event.tick).collect();
        assert_eq!(ticks, [Tick::new(2880), Tick::new(6720)]);
    }

    #[test]
    fn a_section_on_the_tick_of_the_one_before_takes_its_place() {
        let made = sectioned(
            &[section(0.0, 120.0, 4), section(0.0001, 180.0, 4)],
            TicksPerBeat::default(),
        )
        .unwrap();
        assert_eq!(made.merged, 1);
        assert_eq!(made.kept.len(), 1);
        assert_eq!(made.timing.tempo, Bpm::try_from(180.0).unwrap());
    }

    #[test]
    fn no_sections_or_a_tempo_past_the_format_are_refused() {
        assert_eq!(
            sectioned(&[], TicksPerBeat::default()),
            Err(SectionError::Empty)
        );
        sectioned(&[section(0.0, 1e-9, 4)], TicksPerBeat::default()).unwrap_err();
    }

    #[test]
    fn sections_refuse_ticks_that_overflow_while_placing_later_sections() {
        let sections = [
            section(0.0, 60.0, 4),
            section(9_000_000_000_000_000.0, 60.0, 4),
            section(18_000_000_000_000_000.0, 60.0, 4),
        ];
        assert_eq!(
            sectioned(&sections, TicksPerBeat::default()),
            Err(SectionError::OutOfRange(
                "a section's tick is out of range".into()
            ))
        );
    }

    #[test]
    fn sections_refuse_audio_times_and_ticks_outside_the_format() {
        let far_tick = sectioned(
            &[section(0.0, 60.0, 4), section(3_000_000.0, 60.0, 4)],
            TicksPerBeat::default(),
        )
        .unwrap_err();
        assert!(matches!(far_tick, SectionError::OutOfRange(message) if message.contains("tick")));

        let far_time = sectioned(&[section(1e30, 120.0, 4)], TicksPerBeat::default()).unwrap_err();
        assert!(
            matches!(far_time, SectionError::OutOfRange(message) if message.contains("s is out of range"))
        );
    }
}
