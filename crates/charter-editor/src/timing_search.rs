//! Automatic timing search lifecycle, independent of the window displaying it.

use std::path::{Path, PathBuf};

use charter_document::TicksPerBeat;
use charter_document::Timing;

/// The model chosen to find a song's timing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tracker {
    /// Beat This! tracks beats on the CPU.
    #[default]
    BeatThis,
    /// Mapperatorinator finds timing points with graphics acceleration or on the CPU.
    Mapperatorinator,
}

/// Which external artifacts must be downloaded before a timing search can run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimingAssets {
    /// Only the standalone tracker CLI binary is missing.
    Binary,
    /// Only the model weights are missing.
    Weights,
    /// Both the standalone tracker CLI binary and its model weights are missing.
    Both,
}

/// Progress the window can show for the current search.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Finding {
    /// No search pending.
    #[default]
    Idle,
    /// Waiting for approval to download the missing binary and/or weights.
    Asking(TimingAssets),
    /// Downloaded share of the missing binary and/or weights.
    Downloading(TimingAssets, f32),
    /// Waiting for approval to use the CPU.
    NoGpu,
    /// Share of the search completed, if known.
    Running(Option<f32>),
    /// A result is waiting for approval.
    Review,
}

/// Result of receiving a worker's answer.
#[derive(Debug, PartialEq, Eq)]
pub enum SearchResult {
    /// The answer was ignored (cancelled, or there is no open song).
    Ignored,
    /// The timing belongs to another song or resolution.
    Mismatch,
    /// The search failed.
    Failed(String),
    /// A matching timing is now offered for review.
    Review,
}

/// The audio, resolution and tracker belonging to one search.
#[derive(Debug)]
struct Source {
    /// Audio file the worker is searching.
    file: PathBuf,
    /// Song resolution when the worker started.
    resolution: TicksPerBeat,
    /// Model selected for this worker.
    tracker: Tracker,
}

impl Source {
    /// Whether this result still fits the open song.
    fn matches(&self, open: Option<(&Path, TicksPerBeat)>) -> bool {
        open == Some((self.file.as_path(), self.resolution))
    }
}

/// Progress within a live search, never an idle state or a completed review.
#[derive(Debug)]
enum Progress {
    /// Waiting for approval to download the missing binary and/or weights.
    Asking(TimingAssets),
    /// Downloaded share of the missing binary and/or weights.
    Downloading(TimingAssets, f32),
    /// Waiting for approval to use the CPU.
    NoGpu,
    /// Share of the search completed, if known.
    Running(Option<f32>),
}

/// Exactly one live search or review carries its complete source.
#[derive(Debug, Default)]
enum SearchPhase {
    /// No worker or review is active.
    #[default]
    Idle,
    /// A worker is finding timing for this source.
    Finding {
        /// Identity of the searched audio.
        source: Source,
        /// Progress or host question within this search.
        progress: Progress,
    },
    /// Found timing awaiting acceptance against the same source.
    Review {
        /// Identity of the searched audio.
        source: Source,
        /// Whole result awaiting the user's decision.
        timing: Timing,
    },
}

/// State of the automatic timing search, including the song it belongs to.
#[derive(Debug, Default)]
pub struct TimingSearch {
    /// Current search, review or idle state.
    phase: SearchPhase,
    /// Last selected model is retained for a UI displaying its most recent choice.
    last_tracker: Tracker,
}

impl TimingSearch {
    /// The current progress or question.
    #[must_use]
    pub const fn phase(&self) -> Finding {
        match &self.phase {
            SearchPhase::Idle => Finding::Idle,
            SearchPhase::Finding { progress, .. } => match progress {
                Progress::Asking(assets) => Finding::Asking(*assets),
                Progress::Downloading(assets, share) => Finding::Downloading(*assets, *share),
                Progress::NoGpu => Finding::NoGpu,
                Progress::Running(share) => Finding::Running(*share),
            },
            SearchPhase::Review { .. } => Finding::Review,
        }
    }

    /// The model chosen for the last search.
    #[must_use]
    pub const fn tracker(&self) -> Tracker {
        match &self.phase {
            SearchPhase::Idle => self.last_tracker,
            SearchPhase::Finding { source, .. } | SearchPhase::Review { source, .. } => {
                source.tracker
            }
        }
    }

    /// Begin searching for timing in an audio file, unless already busy.
    pub fn start(&mut self, file: PathBuf, resolution: TicksPerBeat, tracker: Tracker) -> bool {
        if !matches!(self.phase, SearchPhase::Idle) {
            return false;
        }
        self.last_tracker = tracker;
        self.phase = SearchPhase::Finding {
            source: Source {
                file,
                resolution,
                tracker,
            },
            progress: Progress::Running(None),
        };
        true
    }

    /// Stop waiting for a running job.
    pub fn cancel(&mut self) {
        if matches!(self.phase, SearchPhase::Finding { .. }) {
            self.phase = SearchPhase::Idle;
        }
    }

    /// Ask whether to download the missing binary and/or model weights.
    pub const fn download_needed(&mut self, assets: TimingAssets) {
        if let SearchPhase::Finding { progress, .. } = &mut self.phase {
            *progress = Progress::Asking(assets);
        }
    }

    /// Ask whether to run on the CPU.
    pub const fn gpu_missing(&mut self) {
        if let SearchPhase::Finding { progress, .. } = &mut self.phase {
            *progress = Progress::NoGpu;
        }
    }

    /// Show binary/weight download progress.
    pub const fn download_progress(&mut self, share: f32) {
        if let SearchPhase::Finding { progress, .. } = &mut self.phase {
            let assets = match *progress {
                Progress::Asking(assets) | Progress::Downloading(assets, _) => assets,
                Progress::NoGpu | Progress::Running(_) => TimingAssets::Weights,
            };
            *progress = Progress::Downloading(assets, share.clamp(0.0, 1.0));
        }
    }

    /// Show the search's progress.
    pub const fn progress(&mut self, share: f32) {
        if let SearchPhase::Finding { progress, .. } = &mut self.phase {
            *progress = Progress::Running(Some(share.clamp(0.0, 1.0)));
        }
    }

    /// Accept the user's choice to download the needed binary and/or weights.
    pub const fn download(&mut self) {
        self.download_progress(0.0);
    }

    /// Accept the user's choice to run on the CPU.
    pub const fn on_cpu(&mut self) {
        if let SearchPhase::Finding { progress, .. } = &mut self.phase {
            *progress = Progress::Running(None);
        }
    }

    /// Stop waiting on a weights or CPU question.
    pub fn decline(&mut self) {
        self.phase = SearchPhase::Idle;
    }

    /// Take the worker's answer, checking that it still belongs to the open song.
    pub fn finish(
        &mut self,
        answer: Result<Timing, String>,
        open: Option<(&Path, TicksPerBeat)>,
        song_open: bool,
    ) -> SearchResult {
        if !matches!(self.phase, SearchPhase::Finding { .. }) {
            return SearchResult::Ignored;
        }
        let SearchPhase::Finding { source, .. } =
            std::mem::replace(&mut self.phase, SearchPhase::Idle)
        else {
            return SearchResult::Ignored;
        };
        if !song_open {
            return SearchResult::Ignored;
        }
        match answer {
            Ok(_) if !source.matches(open) => SearchResult::Mismatch,
            Ok(timing) => {
                self.phase = SearchPhase::Review { source, timing };
                SearchResult::Review
            }
            Err(why) => SearchResult::Failed(why),
        }
    }

    /// The timing offered for review, if any.
    #[must_use]
    pub const fn review(&self) -> Option<&Timing> {
        match &self.phase {
            SearchPhase::Review { timing, .. } => Some(timing),
            SearchPhase::Idle | SearchPhase::Finding { .. } => None,
        }
    }

    /// Take or keep the offered timing, checking the song again before acceptance.
    pub fn decide(
        &mut self,
        use_it: bool,
        open: Option<(&Path, TicksPerBeat)>,
    ) -> Option<Result<Timing, ()>> {
        if !matches!(self.phase, SearchPhase::Review { .. }) {
            return None;
        }
        let SearchPhase::Review { source, timing } =
            std::mem::replace(&mut self.phase, SearchPhase::Idle)
        else {
            return None;
        };
        if !use_it {
            return None;
        }
        if source.matches(open) {
            Some(Ok(timing))
        } else {
            Some(Err(()))
        }
    }

    /// Forget a review belonging to the song being closed.
    pub fn clear_review(&mut self) {
        if matches!(self.phase, SearchPhase::Review { .. }) {
            self.phase = SearchPhase::Idle;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_premature_review_answer_keeps_the_running_search() {
        let mut search = TimingSearch::default();
        let resolution = TicksPerBeat::default();
        search.start(file(), resolution, Tracker::BeatThis);
        assert!(
            search
                .decide(true, Some((Path::new("song.ogg"), resolution)))
                .is_none()
        );
        assert_eq!(search.phase(), Finding::Running(None));
        assert_eq!(
            search.finish(
                Ok(timing()),
                Some((Path::new("song.ogg"), resolution)),
                true
            ),
            SearchResult::Review
        );
    }

    #[test]
    fn a_late_worker_answer_does_not_discard_an_existing_review() {
        let mut search = TimingSearch::default();
        let resolution = TicksPerBeat::default();
        search.start(file(), resolution, Tracker::BeatThis);
        search.finish(
            Ok(timing()),
            Some((Path::new("song.ogg"), resolution)),
            true,
        );
        assert_eq!(
            search.finish(Err("late".into()), None, true),
            SearchResult::Ignored
        );
        assert_eq!(search.phase(), Finding::Review);
        assert!(search.review().is_some());
    }

    fn file() -> PathBuf {
        PathBuf::from("song.ogg")
    }

    fn timing() -> Timing {
        crate::demo::song().timing.clone()
    }

    #[test]
    fn a_search_can_only_start_once_until_the_worker_finishes() {
        let mut search = TimingSearch::default();
        let resolution = TicksPerBeat::default();
        assert!(search.start(file(), resolution, Tracker::BeatThis));
        assert!(!search.start(file(), resolution, Tracker::Mapperatorinator));
        assert_eq!(search.tracker(), Tracker::BeatThis);
        assert_eq!(search.phase(), Finding::Running(None));
    }

    #[test]
    fn cancellation_allows_a_new_search_immediately() {
        let mut search = TimingSearch::default();
        let resolution = TicksPerBeat::default();
        search.start(file(), resolution, Tracker::BeatThis);
        search.download_progress(0.5);
        search.cancel();
        assert_eq!(search.phase(), Finding::Idle);
        assert!(search.start(file(), resolution, Tracker::Mapperatorinator));
        assert_eq!(search.tracker(), Tracker::Mapperatorinator);
        assert!(search.review().is_none());
    }

    #[test]
    fn cancelling_a_weights_or_cpu_question_allows_another_search() {
        let mut search = TimingSearch::default();
        let resolution = TicksPerBeat::default();
        for assets in [
            TimingAssets::Binary,
            TimingAssets::Weights,
            TimingAssets::Both,
        ] {
            assert!(search.start(file(), resolution, Tracker::BeatThis));
            search.download_needed(assets);
            assert_eq!(search.phase(), Finding::Asking(assets));
            search.cancel();
            assert_eq!(search.phase(), Finding::Idle);
        }
        assert!(search.start(file(), resolution, Tracker::BeatThis));
        search.gpu_missing();
        assert_eq!(search.phase(), Finding::NoGpu);
        search.cancel();
        assert_eq!(search.phase(), Finding::Idle);
    }

    #[test]
    fn a_result_for_another_file_is_never_offered() {
        let mut search = TimingSearch::default();
        let resolution = TicksPerBeat::default();
        search.start(file(), resolution, Tracker::BeatThis);
        assert_eq!(
            search.finish(
                Ok(timing()),
                Some((Path::new("other.ogg"), resolution)),
                true
            ),
            SearchResult::Mismatch
        );
        assert!(search.review().is_none());
    }

    #[test]
    fn accepted_timing_is_checked_again_after_review() {
        let mut search = TimingSearch::default();
        let resolution = TicksPerBeat::default();
        search.start(file(), resolution, Tracker::BeatThis);
        assert_eq!(
            search.finish(Ok(timing()), Some((&file(), resolution)), true),
            SearchResult::Review
        );
        assert!(search.review().is_some());
        assert!(matches!(
            search.decide(true, Some((Path::new("other.ogg"), resolution))),
            Some(Err(()))
        ));
        assert!(search.review().is_none());
    }

    #[test]
    fn timing_for_audio_removed_from_an_open_song_is_rejected() {
        let mut search = TimingSearch::default();
        let resolution = TicksPerBeat::default();
        search.start(file(), resolution, Tracker::BeatThis);
        assert_eq!(
            search.finish(Ok(timing()), None, true),
            SearchResult::Mismatch
        );
        assert!(search.review().is_none());
    }

    #[test]
    fn a_cancelled_search_cannot_offer_a_late_result() {
        let mut search = TimingSearch::default();
        let resolution = TicksPerBeat::default();
        search.start(file(), resolution, Tracker::BeatThis);
        search.cancel();
        assert_eq!(
            search.finish(Ok(timing()), Some((&file(), resolution)), true),
            SearchResult::Ignored
        );
        assert!(search.review().is_none());
    }
}
