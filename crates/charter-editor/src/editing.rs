//! Song editing operations shared by window actions and playback.

use std::path::Path;

use charter_document::{
    Anchor, Bpm, LaneIndex, NoteValue, Origin, ResolvedTime, Tick, Ticks, TimeShift, Timing,
    TimingView,
};

use crate::Song;

/// The name of the song's file, or a safe name made from its title.
pub fn file_name(path: Option<&Path>, song: &Song) -> String {
    path.and_then(Path::file_name).map_or_else(
        || {
            let title = &song.document().document().metadata.title;
            format!("{}.json", file_stem(title))
        },
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Make a portable file stem from a title.
fn file_stem(title: &str) -> String {
    // ponytail: names Windows reserves, such as `CON`, pass; a sanitising crate is the upgrade.
    let stem: String = title
        .chars()
        .map(|c| {
            let special = matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|');
            if special || c.is_control() { '_' } else { c }
        })
        .collect();
    if stem.trim_matches(['.', ' ']).is_empty() {
        "untitled".to_owned()
    } else {
        stem
    }
}

/// Number of lanes available for editing in the open chart.
pub fn editable_lanes(song: &Song) -> u16 {
    if song.read_only().is_some() {
        return 0;
    }
    song.chart()
        .and_then(|chart| chart.lanes)
        .map_or(0, u16::from)
}

/// The nearest snap line to an audio moment.
#[must_use]
pub fn nearest_line(timing: TimingView<'_>, at: ResolvedTime, step: Ticks) -> Tick {
    let latest = timing.latest_tick_by(at);
    let below = latest
        .next_on(step)
        .and_then(|next| next.previous_on(step))
        .unwrap_or(latest);
    let above = below.next_on(step).unwrap_or(below);
    let off = |line: Tick| (timing.time_at(line) - at).seconds().abs();
    if off(above) < off(below) {
        above
    } else {
        below
    }
}

/// Where a lane key places its note after accounting for audio input latency.
#[must_use]
pub fn placing_at(song: &Song, input_latency: Option<f64>) -> Tick {
    let step = song
        .document()
        .document()
        .ticks_per_beat
        .note_length(song.snap());
    match step {
        Some(step) if let Some(input_latency) = input_latency => {
            let timing = song.timing();
            let Some(delay) = TimeShift::from_seconds(input_latency) else {
                return song.cursor();
            };
            let now = timing.time_at(song.cursor()) - delay;
            nearest_line(timing, now, step)
        }
        _ => song.cursor(),
    }
}

/// Grow held notes as playback advances, reporting the last refusal.
pub fn grow(
    song: &mut Song,
    holding: &[(LaneIndex, Tick)],
    pressed: &[(LaneIndex, f64)],
    now: ResolvedTime,
) -> Option<String> {
    let step = song
        .document()
        .document()
        .ticks_per_beat
        .note_length(song.snap())?;
    let to = nearest_line(song.timing(), now, step);
    let long = |lane: LaneIndex| {
        pressed.iter().any(|&(held, since)| {
            held == lane
                && ResolvedTime::from_seconds(since)
                    .is_some_and(|since| (now - since).seconds() >= HOLD_AFTER)
        })
    };
    let refusals: Vec<_> = holding
        .iter()
        .filter(|(lane, _)| long(*lane))
        .filter_map(|&(lane, from)| song.stretch(lane, from, to.max(from)).err())
        .collect();
    refusals.last().map(refused)
}

/// Minimum seconds a lane key must be down to grow its tap into a hold.
const HOLD_AFTER: f64 = 0.2;

/// Stretch held notes to the cursor, reporting the last refusal.
pub fn stretch(song: &mut Song, holding: &[(LaneIndex, Tick)]) -> Option<String> {
    let cursor = song.cursor();
    let refusals = holding
        .iter()
        .filter_map(|&(lane, from)| song.stretch(lane, from, cursor).err());
    refusals.last().map(refused)
}

/// Place a sequence of taps from the cursor, advancing it after the last tap.
pub fn pattern(song: &mut Song, steps: &[u16], per_beat: u16, lane: LaneIndex) -> Option<String> {
    let lanes = song
        .chart()
        .and_then(|chart| chart.lanes)
        .map_or(0, u16::from);
    let note_value = NoteValue::from_per_beat(per_beat);
    let resolution = song.document().document().ticks_per_beat;
    let Some(gap) = note_value.and_then(|value| resolution.note_length(value)) else {
        return Some(format!(
            "The song's resolution has no 1/{per_beat} of a beat"
        ));
    };
    if lanes == 0 {
        return None;
    }
    let start = i64::from(song.cursor());
    let gap = i64::from(u32::from(gap));
    let at = |index: usize| {
        let index = i64::try_from(index).ok()?;
        i32::try_from(start.checked_add(index.checked_mul(gap)?)?)
            .ok()
            .map(Tick::new)
    };
    let taps: Vec<(Tick, LaneIndex)> = steps
        .iter()
        .enumerate()
        .filter_map(|(index, step)| {
            let on = u16::from(lane).checked_add(*step)?.checked_rem(lanes)?;
            Some((at(index)?, LaneIndex::new(on)))
        })
        .collect();
    let why = song.add_taps(taps).err().map(refused);
    if why.is_none()
        && let Some(after) = at(steps.len())
    {
        song.jump_to(after);
    }
    why
}

/// The default timing installed by a reset.
///
/// # Panics
///
/// Never: the fixed origin and tempo satisfy their constructors.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "zero seconds and 120 BPM are valid constants"
)]
pub fn fresh_timing() -> Timing {
    Timing {
        anchors: vec![Anchor {
            tick: Tick::new(0),
            seconds: Origin::try_from(0.0).expect("zero is a valid origin"),
        }],
        tempo: Bpm::try_from(120.0).expect("120 is a valid tempo"),
        events: Vec::new(),
    }
}

/// Raise the cursor's tempo by a number of BPM.
pub fn nudge_bpm(song: &mut Song, by: f64) -> Option<String> {
    let (_, bpm) = song.bpm()?;
    let nudged = f64::from(bpm) + by;
    match Bpm::nearest(nudged) {
        Ok(new_bpm) => song.set_bpm(new_bpm).err().map(refused),
        Err(_) => Some(format!("{nudged} is not a tempo")),
    }
}

/// Render a rejected editing operation for the user.
fn refused(refusal: impl std::fmt::Display) -> String {
    format!("Refused: {refusal}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_without_a_path_becomes_a_portable_file_name() {
        let song = Song::new(crate::demo::song(), &[]);
        assert_eq!(file_name(None, &song), "Demo.json");
    }

    #[test]
    fn editing_lanes_are_unavailable_on_a_read_only_song() {
        let song = Song::new(crate::demo::song(), &[]);
        assert_eq!(editable_lanes(&song), 0);
    }

    #[test]
    fn nearest_line_uses_audio_distance() {
        let song = Song::new(crate::demo::song(), &[]);
        let step = song
            .document()
            .document()
            .ticks_per_beat
            .note_length(song.snap())
            .unwrap();
        let at = song.timing().time_at(Tick::new(240));
        assert_eq!(nearest_line(song.timing(), at, step), Tick::new(240));
    }
}
