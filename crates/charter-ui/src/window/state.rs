//! The state the window keeps between frames, beside the open song itself.

#[cfg_attr(
    not(test),
    expect(
        clippy::wildcard_imports,
        reason = "window submodules share one private implementation vocabulary"
    )
)]
use super::*;
use charter_session::Ticket;

/// View activities that can be open alongside one another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LocalActivity {
    /// Settings page.
    Settings,
    /// Keyboard shortcuts help.
    Shortcuts,
    /// About page.
    About,
    /// Confirm reset of the chart's timing.
    ResetTiming,
    /// Installation help for `FFmpeg`.
    Ffmpeg,
    /// Installation help for a standalone timing tracker executable.
    InstallTracker(Tracker),
}

/// One active interaction in the view, including the model's queued questions.
#[derive(Debug)]
pub(super) enum Activity {
    /// One view-owned window or question.
    Local(LocalActivity),
    /// One model-owned question.
    Question(charter_session::Question),
    /// Input latency calibration.
    Calibration,
    /// Timing import window.
    Import,
    /// Timing editor window.
    Timing,
}

impl Activity {
    /// A modal question or calibration takes lane keys; other modeless windows do not.
    pub(super) const fn takes_keyboard(&self) -> bool {
        matches!(
            self,
            Self::Question(_)
                | Self::Calibration
                | Self::Local(
                    LocalActivity::Ffmpeg
                        | LocalActivity::InstallTracker(_)
                        | LocalActivity::ResetTiming
                )
        )
    }
}

/// The single question currently entitled to draw a modal and take the keyboard.
#[derive(Debug)]
pub(super) enum Modal {
    /// A view-owned question.
    Local(LocalActivity),
    /// The highest-priority model question.
    Question(charter_session::Question),
}

/// Lane-key typing state.
#[derive(Debug, Default)]
pub(super) struct Typing {
    /// Which lane keys are down, and which of those placed or removed a note.
    pub(super) lane_keys: keys::LaneKeys,
}

/// Decoded artwork previews retained across undo and redo.
#[derive(Debug, Default)]
pub(super) struct ArtworkPreviews {
    /// Only the last uploaded texture remains in the view.
    pub(super) current: Artwork,
}

/// Local windows and their view-only drafts.
#[derive(Debug, Default)]
pub(super) struct ViewActivities {
    /// Currently visible view windows and local questions.
    open: Vec<LocalActivity>,
    /// The dialog that starts a song, while it shows.
    new_song: Option<new_song::Draft>,
    /// Selection and identity of the current import/export format question.
    format: Option<FormatSelection>,
}

/// The format choice and the prompt identity to which it belongs.
#[derive(Debug)]
struct FormatSelection {
    /// Model identity of the current question.
    id: Ticket,
    /// The selected option within the current question.
    chosen: usize,
}

impl ViewActivities {
    /// Begin editing the new-song form if it was not already showing.
    pub(super) fn begin_new_song(&mut self) -> &mut new_song::Draft {
        self.new_song.get_or_insert_default()
    }

    /// The current form's draft.
    pub(super) const fn new_song(&self) -> Option<&new_song::Draft> {
        self.new_song.as_ref()
    }

    /// Let the form edit its draft without replacing its activity.
    pub(super) const fn new_song_mut(&mut self) -> Option<&mut new_song::Draft> {
        self.new_song.as_mut()
    }

    /// End the new-song form after canceling or installing a song.
    pub(super) fn finish_new_song(&mut self) {
        self.new_song = None;
    }

    /// Preserve a rejected draft and show why it could not be created.
    pub(super) fn new_song_error(&mut self, error: Option<&str>) {
        if let Some(form) = self.new_song_mut() {
            form.error = error.map(str::to_owned);
        }
    }

    /// Selection for this particular format question.
    pub(super) fn format_choice(&mut self, id: Ticket) -> &mut usize {
        let choice = self.format.get_or_insert(FormatSelection { id, chosen: 0 });
        if choice.id != id {
            *choice = FormatSelection { id, chosen: 0 };
        }
        &mut choice.chosen
    }

    /// Forget the answered or canceled format question.
    pub(super) const fn finish_format(&mut self) {
        self.format = None;
    }

    /// Whether this local window or question is visible.
    pub(super) fn is_open(&self, activity: LocalActivity) -> bool {
        self.open.contains(&activity)
    }

    /// Open or close just this local activity.
    pub(super) fn set_open(&mut self, activity: LocalActivity, open: bool) {
        if open && !self.is_open(activity) {
            self.open.push(activity);
        } else if !open {
            self.open.retain(|shown| *shown != activity);
        }
    }

    /// Toggle a view-owned window without closing its peers.
    pub(super) fn toggle(&mut self, activity: LocalActivity) {
        self.set_open(activity, !self.is_open(activity));
    }
}

impl Window {
    /// Gather concurrent model and view activities without copying ownership of their state.
    pub(super) fn active_activities<'a>(
        &'a self,
        session: &'a Session,
    ) -> impl Iterator<Item = Activity> + 'a {
        self.activities
            .is_open(LocalActivity::Ffmpeg)
            .then_some(Activity::Local(LocalActivity::Ffmpeg))
            .into_iter()
            .chain(
                [
                    LocalActivity::InstallTracker(Tracker::BeatThis),
                    LocalActivity::InstallTracker(Tracker::Mapperatorinator),
                ]
                .into_iter()
                .filter(|activity| self.activities.is_open(*activity))
                .map(Activity::Local),
            )
            .chain(session.questions().map(Activity::Question))
            .chain(
                self.activities
                    .is_open(LocalActivity::ResetTiming)
                    .then_some(Activity::Local(LocalActivity::ResetTiming)),
            )
            .chain(
                self.activities
                    .open
                    .iter()
                    .copied()
                    .filter(|activity| {
                        !matches!(
                            activity,
                            LocalActivity::Ffmpeg
                                | LocalActivity::InstallTracker(_)
                                | LocalActivity::ResetTiming
                        )
                    })
                    .map(Activity::Local),
            )
            .chain(self.calibration.is_open().then_some(Activity::Calibration))
            .chain(self.import.is_open().then_some(Activity::Import))
            .chain(self.sync.is_open().then_some(Activity::Timing))
    }

    /// Tool installation help precedes the session's ordered questions; reset waits behind them.
    pub(super) fn modal(&self, session: &Session) -> Option<Modal> {
        self.active_activities(session)
            .find_map(|activity| match activity {
                Activity::Local(
                    local @ (LocalActivity::Ffmpeg
                    | LocalActivity::InstallTracker(_)
                    | LocalActivity::ResetTiming),
                ) => Some(Modal::Local(local)),
                Activity::Question(question) => Some(Modal::Question(question)),
                Activity::Local(
                    LocalActivity::Settings | LocalActivity::Shortcuts | LocalActivity::About,
                )
                | Activity::Calibration
                | Activity::Import
                | Activity::Timing => None,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_format_question_with_the_same_options_starts_unselected() {
        let mut session = Session::default();
        let [first, second] = std::array::from_fn(|_| {
            session.update(Action::InstallFfmpeg);
            let requests = session.take_requests();
            let [Request::InstallFfmpeg { ticket }] = requests.as_slice() else {
                panic!("expected an installation ticket");
            };
            let current = *ticket;
            session.answer(Answer::Ffmpeg {
                ticket: current,
                result: charter_session::InstallJob::Failed {
                    why: "offline".into(),
                },
            });
            current
        });
        let mut activities = ViewActivities::default();
        *activities.format_choice(first) = 1;
        assert_eq!(*activities.format_choice(first), 1);
        assert_eq!(*activities.format_choice(second), 0);
    }
}
