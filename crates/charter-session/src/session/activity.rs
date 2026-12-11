//! Identity and phase of independent host-backed activities.

use crate::{Ticket, TimingJob};
use charter_document::{TicksPerBeat, Timing};
use charter_editor::timing_search::{SearchResult, TimingSearch, Tracker};
use std::path::{Path, PathBuf};

/// One timing search, with the ticket valid only while its worker can answer.
#[derive(Debug, Default)]
pub(super) struct TimingActivity {
    /// Search's progress and source.
    search: TimingSearch,
    /// Active worker identity, absent once its result is ready for review.
    ticket: Option<Ticket>,
}

/// User-visible result of a current timing worker's answer.
pub(super) enum TimingReport {
    /// A matching search finished or failed.
    Found(SearchResult),
    /// The attempted worker could not start.
    Refused(String),
}

impl TimingActivity {
    /// Begin a search and bind its host identity atomically.
    pub(super) fn begin(
        &mut self,
        ticket: Ticket,
        file: PathBuf,
        resolution: TicksPerBeat,
        tracker: Tracker,
    ) -> bool {
        if !self.search.start(file, resolution, tracker) {
            return false;
        }
        self.ticket = Some(ticket);
        true
    }

    /// Search state visible to the view.
    pub(super) const fn search(&self) -> &TimingSearch {
        &self.search
    }

    /// The current worker's identity.
    pub(super) const fn ticket(&self) -> Option<Ticket> {
        self.ticket
    }

    /// Revoke a worker and its pending search.
    pub(super) fn cancel(&mut self) {
        self.ticket = None;
        self.search.cancel();
    }

    /// Forget the prior song's pending review as well as its worker.
    pub(super) fn song_replaced(&mut self) {
        self.search.clear_review();
        self.cancel();
    }

    /// Resolve a download question only while this search is asking it.
    pub(super) fn weights(&mut self, accept: bool) -> Option<Ticket> {
        if !matches!(
            self.search.phase(),
            charter_editor::timing_search::Finding::Asking(_)
        ) {
            return None;
        }
        if accept && let Some(ticket) = self.ticket {
            self.search.download();
            return Some(ticket);
        }
        self.ticket = None;
        self.search.decline();
        None
    }

    /// Resolve a CPU question only while this search is asking it.
    pub(super) fn cpu(&mut self, accept: bool) -> Option<Ticket> {
        if self.search.phase() != charter_editor::timing_search::Finding::NoGpu {
            return None;
        }
        if accept && let Some(ticket) = self.ticket {
            self.search.on_cpu();
            return Some(ticket);
        }
        self.ticket = None;
        self.search.decline();
        None
    }

    /// Accept a report and transition the search only for its active ticket.
    pub(super) fn report(
        &mut self,
        ticket: Ticket,
        result: TimingJob,
        open: Option<(&Path, TicksPerBeat)>,
        song_open: bool,
    ) -> Option<TimingReport> {
        if self.ticket != Some(ticket) {
            return None;
        }
        match result {
            TimingJob::Found(found) => {
                self.ticket = None;
                Some(TimingReport::Found(
                    self.search.finish(found, open, song_open),
                ))
            }
            TimingJob::Refused { why } => {
                self.cancel();
                Some(TimingReport::Refused(why))
            }
            TimingJob::FindingProgress(share) => {
                self.search.progress(share);
                None
            }
            TimingJob::DownloadNeeded(assets) => {
                self.search.download_needed(assets);
                None
            }
            TimingJob::DownloadProgress(share) => {
                self.search.download_progress(share);
                None
            }
            TimingJob::GpuMissing => {
                self.search.gpu_missing();
                None
            }
        }
    }

    /// Take a found result only if it still fits the open song.
    pub(super) fn decide(
        &mut self,
        use_it: bool,
        open: Option<(&Path, TicksPerBeat)>,
    ) -> Option<Result<Timing, ()>> {
        self.search.decide(use_it, open)
    }
}

/// Audio preparation retains both path and answer identity until audio changes.
#[derive(Debug, Default)]
pub(super) struct AudioActivity(Option<(PathBuf, Ticket)>);

impl AudioActivity {
    /// The audio file selected for preparation.
    pub(super) fn wanted(&self) -> Option<&Path> {
        self.0.as_ref().map(|(file, _)| file.as_path())
    }

    /// The current decoder's identity.
    pub(super) const fn ticket(&self) -> Option<Ticket> {
        match &self.0 {
            Some((_, ticket)) => Some(*ticket),
            None => None,
        }
    }

    /// Replace the decoder source; old answers can no longer match.
    pub(super) fn select(&mut self, file: Option<PathBuf>, ticket: Ticket) {
        self.0 = file.map(|file| (file, ticket));
    }

    /// Whether this report came from the selected source's decoder.
    pub(super) fn accepts(&self, ticket: Ticket) -> bool {
        self.ticket() == Some(ticket)
    }
}

/// One external binary installation, independent of timing and audio.
#[derive(Debug, Default)]
pub(super) struct InstallActivity(Option<Ticket>);

impl InstallActivity {
    /// The active installer's identity.
    pub(super) const fn ticket(&self) -> Option<Ticket> {
        self.0
    }

    /// Begin installation if none is currently underway.
    pub(super) const fn start(&mut self, ticket: Ticket) {
        if self.0.is_none() {
            self.0 = Some(ticket);
        }
    }

    /// Reject stale replies and clear a completed installation.
    pub(super) fn accept(&mut self, ticket: Ticket, finished: bool) -> bool {
        if self.0 != Some(ticket) {
            return false;
        }
        if finished {
            self.0 = None;
        }
        true
    }

    /// Revoke the current installer's identity.
    pub(super) const fn cancel(&mut self) {
        self.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use charter_document::TicksPerBeat;
    use charter_editor::timing_search::Finding;

    #[test]
    fn a_timing_ticket_is_reserved_only_for_a_search_that_actually_started() {
        let mut activity = TimingActivity::default();
        let resolution = TicksPerBeat::default();
        assert!(activity.begin(
            Ticket(1),
            PathBuf::from("first.ogg"),
            resolution,
            Tracker::BeatThis
        ));
        assert!(!activity.begin(
            Ticket(2),
            PathBuf::from("second.ogg"),
            resolution,
            Tracker::Mapperatorinator
        ));
        assert_eq!(activity.ticket(), Some(Ticket(1)));
        assert_eq!(activity.search().phase(), Finding::Running(None));
        activity.cancel();
        assert_eq!(activity.ticket(), None);
        assert_eq!(activity.search().phase(), Finding::Idle);
    }

    #[test]
    fn replacing_an_audio_file_revokes_its_old_ticket_even_at_the_same_path() {
        let mut activity = AudioActivity::default();
        activity.select(Some(PathBuf::from("a.ogg")), Ticket(1));
        activity.select(Some(PathBuf::from("a.ogg")), Ticket(2));
        assert!(!activity.accepts(Ticket(1)));
        assert!(activity.accepts(Ticket(2)));
    }
}
