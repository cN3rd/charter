//! Automatic timing search lifecycle, independent of the window displaying it.

use std::path::{Path, PathBuf};

use charter_core::{TicksPerBeat, Timing};

/// The model chosen to find a song's timing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tracker {
    /// Beat This! tracks beats on the CPU.
    #[default]
    BeatThis,
    /// Mapperatorinator finds timing points with graphics acceleration or on the CPU.
    Mapperatorinator,
}

/// Progress the window can show for the current search.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Finding {
    /// No search pending.
    #[default]
    Idle,
    /// Waiting for approval to download weights.
    Asking,
    /// Downloaded share of the weights.
    Downloading(f32),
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

/// State of the automatic timing search, including the song it belongs to.
#[derive(Debug, Default)]
pub struct TimingSearch {
    /// Progress shown in the window.
    phase: Finding,
    /// Audio and resolution the worker was started for.
    file: Option<(PathBuf, TicksPerBeat)>,
    /// Result pending the user's review.
    found: Option<Timing>,
    /// Model chosen by the user.
    tracker: Tracker,
}

impl TimingSearch {
    /// The current progress or question.
    #[must_use]
    pub const fn phase(&self) -> Finding {
        self.phase
    }

    /// The model chosen for the last search.
    #[must_use]
    pub const fn tracker(&self) -> Tracker {
        self.tracker
    }

    /// Begin searching for timing in an audio file, unless already busy.
    pub fn start(&mut self, file: PathBuf, resolution: TicksPerBeat, tracker: Tracker) -> bool {
        if self.phase != Finding::Idle {
            return false;
        }
        self.file = Some((file, resolution));
        self.tracker = tracker;
        self.phase = Finding::Running(None);
        true
    }

    /// Stop waiting for a running job.
    pub fn cancel(&mut self) {
        if matches!(
            self.phase,
            Finding::Running(_) | Finding::Downloading(_) | Finding::Asking | Finding::NoGpu
        ) {
            self.decline();
        }
    }

    /// Ask whether to download the model weights.
    pub const fn weights_needed(&mut self) {
        self.phase = Finding::Asking;
    }

    /// Ask whether to run on the CPU.
    pub const fn gpu_missing(&mut self) {
        self.phase = Finding::NoGpu;
    }

    /// Show weight download progress.
    pub const fn weights_progress(&mut self, share: f32) {
        self.phase = Finding::Downloading(share.clamp(0.0, 1.0));
    }

    /// Show the search's progress.
    pub const fn progress(&mut self, share: f32) {
        self.phase = Finding::Running(Some(share.clamp(0.0, 1.0)));
    }

    /// Accept the user's choice to download weights.
    pub const fn download(&mut self) {
        self.phase = Finding::Downloading(0.0);
    }

    /// Accept the user's choice to run on the CPU.
    pub const fn on_cpu(&mut self) {
        self.phase = Finding::Running(None);
    }

    /// Stop waiting on a weights or CPU question.
    pub fn decline(&mut self) {
        self.phase = Finding::Idle;
        self.file = None;
    }

    /// Take the worker's answer, checking that it still belongs to the open song.
    pub fn finish(
        &mut self,
        answer: Result<Timing, String>,
        open: Option<(&Path, TicksPerBeat)>,
        song_open: bool,
    ) -> SearchResult {
        self.phase = Finding::Idle;
        let asked = self.file.take();
        if !song_open {
            return SearchResult::Ignored;
        }
        match answer {
            Ok(_)
                if asked
                    .as_ref()
                    .map(|(path, resolution)| (path.as_path(), *resolution))
                    != open =>
            {
                SearchResult::Mismatch
            }
            Ok(timing) => {
                self.phase = Finding::Review;
                self.file = asked;
                self.found = Some(timing);
                SearchResult::Review
            }
            Err(why) => SearchResult::Failed(why),
        }
    }

    /// The timing offered for review, if any.
    #[must_use]
    pub const fn review(&self) -> Option<&Timing> {
        self.found.as_ref()
    }

    /// Take or keep the offered timing, checking the song again before acceptance.
    pub fn decide(
        &mut self,
        use_it: bool,
        open: Option<(&Path, TicksPerBeat)>,
    ) -> Option<Result<Timing, ()>> {
        let timing = self.found.take()?;
        self.phase = Finding::Idle;
        let asked = self.file.take();
        if !use_it {
            return None;
        }
        if asked
            .as_ref()
            .map(|(path, resolution)| (path.as_path(), *resolution))
            == open
        {
            Some(Ok(timing))
        } else {
            Some(Err(()))
        }
    }

    /// Forget a review belonging to the song being closed.
    pub fn clear_review(&mut self) {
        if self.phase == Finding::Review {
            self.found = None;
            self.decline();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> PathBuf {
        PathBuf::from("song.ogg")
    }

    fn timing() -> Timing {
        crate::demo::song().document().timing.clone()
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
        search.weights_progress(0.5);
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
        for phase in [Finding::Asking, Finding::NoGpu] {
            assert!(search.start(file(), resolution, Tracker::BeatThis));
            if phase == Finding::Asking {
                search.weights_needed();
            } else {
                search.gpu_missing();
            }
            search.cancel();
            assert_eq!(search.phase(), Finding::Idle);
        }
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
}
