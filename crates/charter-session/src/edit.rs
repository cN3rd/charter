//! Timing edits requested by the timing view and applied to the song.

use charter_core::{Bpm, ResolvedTime, Tick, TimeShift};
use charter_editor::{Pin, Refusal, Scale, Song};

/// An edit the timing window makes to a song's timing.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// Makes the beat on `tick` fall at this audio moment, anchoring it there.
    Sync {
        /// Beat to pin.
        tick: Tick,
        /// Moment in the audio.
        seconds: ResolvedTime,
    },
    /// Sets the tempo starting at this anchor, accounting for stops, delays and warps.
    SetBpmAt {
        /// Anchor beginning the segment.
        tick: Tick,
        /// Tempo to set on that segment.
        bpm: Bpm,
    },
    /// Removes the anchors on the ticks.
    Unsync(Vec<Tick>),
    /// Moves each anchor on a first tick to the beat on its second, keeping their moments.
    MoveAnchors(Vec<(Tick, Tick)>),
    /// Moves the anchors on the ticks by an audio span, merged into the step before when `merge`.
    Nudge {
        /// Anchors to shift in the audio.
        ticks: Vec<Tick>,
        /// Signed audio span.
        by: TimeShift,
        /// Whether to join the preceding nudge in undo history.
        merge: bool,
    },
    /// Sets the tempo after the last anchor.
    TailBpm {
        /// Tempo beyond the last anchor.
        bpm: Bpm,
        /// Whether to join the preceding adjustment in undo history.
        merge: bool,
    },
    /// Doubles, or halves, the tempo after each anchor on the ticks.
    Scale {
        /// Anchors whose following segments change tempo.
        ticks: Vec<Tick>,
        /// Whether to double or halve their tempo.
        scale: Scale,
    },
    /// Makes these the anchors, with this tempo after the last, as a fit does.
    Repin {
        /// Replacement anchors, in tick order.
        pins: Vec<Pin>,
        /// Tempo beyond the last replacement anchor.
        tail: Bpm,
    },
}

impl Edit {
    /// Makes the edit to `song`, as one step.
    ///
    /// # Errors
    ///
    /// Whatever the song refuses the edit for, such as an anchor passing its neighbour.
    pub fn apply(&self, song: &mut Song) -> Result<(), Refusal> {
        match self {
            Self::Sync { tick, seconds } => song.sync(*tick, *seconds),
            Self::SetBpmAt { tick, bpm } => song.set_bpm_at(*tick, *bpm),
            Self::Unsync(ticks) => song.unsync_anchors(ticks),
            Self::MoveAnchors(moves) => song.move_anchors(moves),
            Self::Nudge { ticks, by, merge } => song.nudge_anchors(ticks, *by, *merge),
            Self::TailBpm { bpm, merge } => song.set_tail_bpm(*bpm, *merge),
            Self::Scale { ticks, scale } => song.scale_tempo(ticks, *scale),
            Self::Repin { pins, tail } => song.repin(pins, *tail, false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timing_edit_changes_the_tail_tempo_as_one_undoable_step() {
        let mut song = Song::new(
            charter_stepmania::demo::song(),
            crate::test_support::PLUGINS,
        );
        let before = song.document().document().timing.tempo;
        let changed = Bpm::try_from(137.0).unwrap();
        Edit::TailBpm {
            bpm: changed,
            merge: false,
        }
        .apply(&mut song)
        .unwrap();
        assert_eq!(song.document().document().timing.tempo, changed);
        song.undo().unwrap();
        assert_eq!(song.document().document().timing.tempo, before);
        song.redo().unwrap();
        assert_eq!(song.document().document().timing.tempo, changed);
    }
}
