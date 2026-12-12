//! Pending file operations and answers independent of their dialogs.

use std::path::{Path, PathBuf};

use crate::Ticket;
use charter_editor::Song;
use charter_editor::exchange::{Choice, Choosing, Exporting, Pending};
use charter_editor::file_flow::{FileFlow, Next, SaveDecision};

/// Title of a new song without one typed or found in audio tags.
pub const UNTITLED: &str = "Untitled";
/// Artist of a new song without one typed or found in audio tags.
pub const UNKNOWN_ARTIST: &str = "Unknown artist";

/// Position of a format offered for an import or export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormatId(pub usize);

/// Question the session is waiting for the view to present.
#[derive(Clone, Debug)]
pub enum Prompt {
    /// Create a song using the view's editable draft.
    NewSong,
    /// Decide what to do with edits before replacing or closing the song.
    SaveChanges,
    /// Restore changes found in an autosave.
    Restore,
    /// Accept tags from an audio file.
    OfferTags,
    /// Select the plugin format that reads or writes the chosen file.
    ChooseFormat {
        /// Identity of this format question, distinct from its displayed choices.
        id: Ticket,
        /// Whether this choice is importing rather than exporting.
        importing: bool,
    },
}

/// Where accepted tags from an audio file belong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagTarget {
    /// The new-song draft.
    Draft,
    /// The open song.
    Song,
}

/// Tags read from an audio file, pending a decision.
#[derive(Debug)]
pub struct Offer {
    /// Where accepted tags belong.
    pub target: TagTarget,
    /// Title from the audio tags, if it would change the song's title.
    pub title: Option<String>,
    /// Artist from the audio tags, if it would change the song's artist.
    pub artist: Option<String>,
}

/// What would lose the open song's unsaved changes.
#[derive(Debug)]
pub enum Discard {
    /// Closing the window.
    Close,
    /// Opening another song, read from `path` unless it is the demo.
    Open {
        /// The opened song's file, or none for the demo.
        path: Option<PathBuf>,
        /// The replacement song, held until the current song can be discarded.
        song: Box<Song>,
        /// Whether the song is the autosave, restored.
        restored: bool,
        /// The audio file dropped on the song, when an autosave kept it.
        audio: Option<PathBuf>,
        /// Artwork bytes kept by the autosave until this song opens.
        artwork: Option<Vec<u8>>,
        /// What to tell the user once it is open.
        note: Option<String>,
    },
}

/// Unsaved changes from an earlier run, pending a restore decision.
#[derive(Debug)]
pub struct Restoring {
    /// File the autosaved song belongs to, if one was chosen.
    pub path: Option<PathBuf>,
    /// Audio file dropped onto the autosaved song, if any.
    pub audio: Option<PathBuf>,
    /// The autosaved song to offer for restoration.
    pub song: Box<Song>,
    /// Artwork bytes not yet saved beside the song, if any.
    pub artwork: Option<Vec<u8>>,
}

/// How far the session is in closing, once the user chose to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Leaving {
    /// No close request is under way.
    #[default]
    Staying,
    /// The host's window is to be told to close.
    Now,
    /// Closing, whatever changes are left: a close request goes through.
    Going,
}

/// Editable new-song draft state; audio and tag decisions disappear together on cancellation.
#[derive(Debug, Default)]
struct Draft {
    /// Audio selected for the draft.
    audio: Option<PathBuf>,
    /// Exactly one tag decision for the selected draft audio.
    tags: DraftTags,
}

/// Draft tags move from comparison to accepted prefill, never both at once.
#[derive(Debug, Default)]
enum DraftTags {
    /// No tag decision is outstanding.
    #[default]
    None,
    /// Audio tags the view must compare to its current draft text.
    Comparing((PathBuf, Offer)),
    /// Accepted values waiting to fill the draft text.
    Prefill(Offer),
}

/// One in-flight export whose companions can fail independently of the main file.
#[derive(Debug)]
struct PendingExport {
    /// Identity of the write.
    ticket: Ticket,
    /// Main file destination and eventual success message.
    plan: Exporting,
    /// Other destinations this write may report failures for.
    companions: Vec<PathBuf>,
}

/// Closing and replacing a song through the unsaved-changes decision.
#[derive(Debug, Default)]
struct ReplacementActivity {
    /// Existing unsaved-change decision state machine.
    pending: FileFlow<Discard>,
    /// Window close progress.
    leaving: Leaving,
}

impl ReplacementActivity {
    /// Begin closing, holding the close when the current song is modified.
    fn request_close(&mut self, modified: bool) {
        if self.leaving != Leaving::Staying {
            return;
        }
        if modified {
            self.pending.before_replace(true, Discard::Close);
        } else {
            self.close_sent();
        }
    }

    /// Hold a replacement while unsaved work awaits a decision.
    fn before_replace(&mut self, modified: bool, discard: Discard) -> Option<Discard> {
        self.pending.before_replace(modified, discard)
    }

    /// Resolve a queued unsaved-work question.
    fn answer(&mut self, decision: SaveDecision) -> Next<Discard> {
        self.pending.answer(decision)
    }

    /// Continue a queued replacement only after its save succeeded.
    fn saved(&mut self, success: bool) -> Option<Discard> {
        self.pending.saved(success)
    }

    /// Advance the window toward closing.
    const fn close_sent(&mut self) {
        self.leaving = Leaving::Going;
    }

    /// Finish an unsaved-work decision before requesting close.
    const fn close_now(&mut self) {
        self.leaving = Leaving::Now;
    }
}

/// File flow and decisions waiting on the host or user.
#[derive(Debug, Default)]
pub struct Files {
    /// Song replacement and close decisions.
    replacement: ReplacementActivity,
    /// Independent autosave restoration offer.
    restore: Option<Restoring>,
    /// Audio metadata question, independent of file replacement.
    tags: Option<Offer>,
    /// Platform data folder displayed on the settings page.
    data_folder: Option<PathBuf>,
    /// Plugin import/export choice and its question identity.
    format: Option<(Ticket, Choosing)>,
    /// Export waiting for the host to finish writing all its files.
    exporting: Option<PendingExport>,
    /// Active new-song form and its audio and tag decisions.
    draft: Option<Draft>,
}

impl Files {
    /// Begin closing, without bypassing the current song's unsaved work.
    pub fn request_close(&mut self, modified: bool) {
        self.replacement.request_close(modified);
    }

    /// Hold a replacement while unsaved work awaits a decision.
    pub fn before_replace(&mut self, modified: bool, discard: Discard) -> Option<Discard> {
        self.replacement.before_replace(modified, discard)
    }

    /// Resolve a queued unsaved-work question.
    pub fn answer_save_changes(&mut self, decision: SaveDecision) -> Next<Discard> {
        self.replacement.answer(decision)
    }

    /// Carry on with queued replacement only after its save succeeded.
    pub fn saved(&mut self, success: bool) -> Option<Discard> {
        self.replacement.saved(success)
    }

    /// Advance the window toward closing.
    pub const fn close_sent(&mut self) {
        self.replacement.close_sent();
    }

    /// Finish the unsaved-work decision before requesting close.
    pub const fn close_now(&mut self) {
        self.replacement.close_now();
    }

    /// Store the autosaved song until a user decides what to do with it.
    pub fn offer_restore(&mut self, restoring: Restoring) {
        self.restore = Some(restoring);
    }

    /// Consume the autosaved song once the user decides.
    pub const fn take_restore(&mut self) -> Option<Restoring> {
        self.restore.take()
    }

    /// Offer matching plugin formats without disturbing an export write.
    pub fn offer_formats(&mut self, id: Ticket, choosing: Choosing) {
        self.format = Some((id, choosing));
    }

    /// Cancel an outstanding format decision.
    pub fn cancel_format(&mut self) {
        self.format = None;
    }

    /// Take one selected plugin format and its original file.
    pub fn choose_format(&mut self, index: FormatId) -> Option<(Choice, Pending)> {
        let (_, mut choice) = self
            .format
            .take_if(|(_, choice)| index.0 < choice.formats.len())?;
        Some((choice.formats.swap_remove(index.0), choice.file))
    }

    /// Store the configured platform data folder.
    pub fn set_data_folder(&mut self, folder: Option<PathBuf>) {
        self.data_folder = folder;
    }

    /// Begin a write, returning false while an earlier export is still outstanding.
    pub fn start_export(
        &mut self,
        ticket: Ticket,
        plan: Exporting,
        companions: Vec<PathBuf>,
    ) -> bool {
        if self.exporting.is_some() {
            return false;
        }
        self.exporting = Some(PendingExport {
            ticket,
            plan,
            companions,
        });
        true
    }

    /// Awaiting identity of the active export, if any.
    #[must_use]
    pub const fn export_ticket(&self) -> Option<Ticket> {
        match &self.exporting {
            Some(active) => Some(active.ticket),
            None => None,
        }
    }

    /// Acknowledge only a matching write's destination and identity.
    pub fn export_written(&mut self, ticket: Ticket, path: &Path) -> Option<String> {
        self.exporting
            .take_if(|active| active.ticket == ticket && active.plan.path == path)
            .map(|completed| completed.plan.message)
    }

    /// Ignore stale or unrelated write failures; return whether this export failed.
    pub fn export_failed(&mut self, ticket: Ticket, path: &Path) -> bool {
        self.exporting
            .take_if(|active| {
                active.ticket == ticket
                    && (active.plan.path == path
                        || active.companions.iter().any(|companion| companion == path))
            })
            .is_some()
    }

    /// Invalidate a write when the song is replaced.
    pub fn cancel_export(&mut self) {
        self.exporting = None;
    }

    /// Unsaved-work decision before closing or replacing a song.
    #[must_use]
    pub const fn pending(&self) -> &FileFlow<Discard> {
        &self.replacement.pending
    }

    /// Window close progress.
    #[must_use]
    pub const fn leaving(&self) -> Leaving {
        self.replacement.leaving
    }

    /// Autosaved song awaiting a decision.
    #[must_use]
    pub const fn restoring(&self) -> Option<&Restoring> {
        self.restore.as_ref()
    }

    /// Import or export formats awaiting a selection.
    #[must_use]
    pub const fn choosing(&self) -> Option<&Choosing> {
        match &self.format {
            Some((_, choice)) => Some(choice),
            None => None,
        }
    }

    /// User-selected data folder shown in settings.
    #[must_use]
    pub const fn data_folder(&self) -> Option<&PathBuf> {
        self.data_folder.as_ref()
    }

    /// Whether a new-song form is active.
    #[must_use]
    pub const fn new_song(&self) -> bool {
        self.draft.is_some()
    }

    /// Audio selected for the current new-song form.
    #[must_use]
    pub const fn draft_audio(&self) -> Option<&PathBuf> {
        match &self.draft {
            Some(draft) => draft.audio.as_ref(),
            None => None,
        }
    }

    /// Tags awaiting comparison with the editable new-song fields.
    #[must_use]
    pub const fn draft_tags(&self) -> Option<&(PathBuf, Offer)> {
        match &self.draft {
            Some(Draft {
                tags: DraftTags::Comparing(pending),
                ..
            }) => Some(pending),
            Some(_) | None => None,
        }
    }

    /// Metadata offered to the active song or draft.
    #[must_use]
    pub const fn offer(&self) -> Option<&Offer> {
        self.tags.as_ref()
    }

    /// Open a new-song draft, without interrupting other file questions.
    pub fn start_draft(&mut self) {
        self.draft.get_or_insert_default();
    }

    /// Cancel a draft and only the metadata offer belonging to it.
    pub fn cancel_draft(&mut self) {
        self.draft = None;
        self.dismiss_draft_offer();
    }

    /// Select audio in a draft, invalidating earlier tag reads.
    pub fn select_draft_audio(&mut self, file: PathBuf) {
        self.draft = Some(Draft {
            audio: Some(file),
            tags: DraftTags::None,
        });
        self.dismiss_draft_offer();
    }

    /// Store tags only if the selected draft audio still matches.
    pub fn read_draft_tags(&mut self, file: &Path, tags: Offer) {
        if let Some(draft) = &mut self.draft
            && draft.audio.as_deref() == Some(file)
        {
            draft.tags = DraftTags::Comparing((file.to_path_buf(), tags));
        }
    }

    /// Compare newly read tags to the text shown by the view.
    pub fn compare_draft_tags(&mut self, blank: bool, differs: bool) {
        let Some(draft) = &mut self.draft else {
            return;
        };
        if !matches!(draft.tags, DraftTags::Comparing(_)) {
            return;
        }
        let DraftTags::Comparing((file, offered)) = std::mem::take(&mut draft.tags) else {
            return;
        };
        if draft.audio.as_ref() != Some(&file) || !differs {
            return;
        }
        if blank {
            draft.tags = DraftTags::Prefill(offered);
        } else {
            self.tags = Some(offered);
        }
    }

    /// Accept offered tags, leaving draft text to the view.
    pub fn accept_offer(&mut self) -> Option<Offer> {
        let offer = self.tags.take()?;
        if offer.target == TagTarget::Draft {
            if let Some(draft) = &mut self.draft {
                draft.tags = DraftTags::Prefill(offer);
            }
            None
        } else {
            Some(offer)
        }
    }

    /// Keep an offer for a currently active song.
    pub fn offer_tags(&mut self, offer: Offer) {
        self.tags = Some(offer);
    }

    /// Dismiss the currently offered tags.
    pub fn dismiss_offer(&mut self) {
        self.tags = None;
    }

    /// Clear a draft offer without disturbing an offer for the open song.
    fn dismiss_draft_offer(&mut self) {
        if self
            .tags
            .as_ref()
            .is_some_and(|offer| offer.target == TagTarget::Draft)
        {
            self.tags = None;
        }
    }

    /// Take the accepted tag values once.
    pub fn take_prefill(&mut self) -> Option<Offer> {
        let draft = self.draft.as_mut()?;
        if !matches!(draft.tags, DraftTags::Prefill(_)) {
            return None;
        }
        match std::mem::take(&mut draft.tags) {
            DraftTags::Prefill(offer) => Some(offer),
            DraftTags::None | DraftTags::Comparing(_) => None,
        }
    }

    /// All file questions awaiting an answer, in presentation order.
    pub fn questions(&self) -> impl Iterator<Item = Prompt> + '_ {
        let format = self
            .format
            .as_ref()
            .map(|(id, choice)| Prompt::ChooseFormat {
                id: *id,
                importing: matches!(choice.file, Pending::Import { .. }),
            });
        [
            self.restoring().is_some().then_some(Prompt::Restore),
            self.pending().is_asking().then_some(Prompt::SaveChanges),
            self.offer().is_some().then_some(Prompt::OfferTags),
            format,
            self.new_song().then_some(Prompt::NewSong),
        ]
        .into_iter()
        .flatten()
    }

    /// The most immediate question the session needs the view to ask.
    #[must_use]
    pub fn prompt(&self) -> Option<Prompt> {
        self.questions().next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reopening_a_draft_preserves_its_audio_and_unreviewed_tags() {
        let mut files = Files::default();
        let file = PathBuf::from("audio.ogg");
        files.select_draft_audio(file.clone());
        files.read_draft_tags(
            &file,
            Offer {
                target: TagTarget::Draft,
                title: Some("read title".into()),
                artist: None,
            },
        );
        files.start_draft();
        assert_eq!(files.draft_audio(), Some(&file));
        assert!(files.take_prefill().is_none());
        files.compare_draft_tags(true, true);
        assert_eq!(
            files.take_prefill().unwrap().title.as_deref(),
            Some("read title")
        );
    }

    #[test]
    fn replacing_draft_audio_clears_its_tags_and_rejects_old_reads() {
        for blank in [false, true] {
            let mut files = Files::default();
            let old = PathBuf::from("old.ogg");
            files.select_draft_audio(old.clone());
            let tags = || Offer {
                target: TagTarget::Draft,
                title: Some("old title".into()),
                artist: None,
            };
            files.read_draft_tags(&old, tags());
            files.compare_draft_tags(blank, true);
            files.select_draft_audio("new.ogg".into());
            files.read_draft_tags(&old, tags());
            files.compare_draft_tags(true, true);
            assert!(files.offer().is_none());
            assert!(files.draft_tags().is_none());
            assert!(files.take_prefill().is_none());
            assert!(files.new_song());
        }
    }

    #[test]
    fn cancelling_an_export_rejects_its_late_answers_at_a_reused_path() {
        let mut files = Files::default();
        let plan = || Exporting {
            path: "out.chart".into(),
            message: "export completed".into(),
        };
        assert!(files.start_export(Ticket(1), plan(), vec![]));
        files.cancel_export();
        assert!(
            files
                .export_written(Ticket(1), Path::new("out.chart"))
                .is_none()
        );
        assert!(files.start_export(Ticket(2), plan(), vec![]));
        assert!(!files.export_failed(Ticket(1), Path::new("out.chart")));
        assert!(
            files
                .export_written(Ticket(1), Path::new("out.chart"))
                .is_none()
        );
        assert_eq!(
            files.export_written(Ticket(2), Path::new("out.chart")),
            Some("export completed".into())
        );
        assert!(
            files
                .export_written(Ticket(2), Path::new("out.chart"))
                .is_none()
        );
    }

    #[test]
    fn a_late_comparison_keeps_tags_already_accepted_for_prefill() {
        let file = PathBuf::from("audio.ogg");
        let mut files = Files::default();
        files.select_draft_audio(file.clone());
        files.read_draft_tags(
            &file,
            Offer {
                target: TagTarget::Draft,
                title: Some("accepted title".into()),
                artist: None,
            },
        );
        files.compare_draft_tags(true, true);
        files.compare_draft_tags(false, false);
        assert_eq!(
            files.take_prefill().unwrap().title.as_deref(),
            Some("accepted title")
        );
        assert!(files.take_prefill().is_none());
    }

    #[test]
    fn question_traversal_orders_offers_without_consuming_them() {
        let mut files = Files::default();
        files.start_draft();
        files.offer_tags(Offer {
            target: TagTarget::Song,
            title: Some("title".into()),
            artist: None,
        });
        let mut questions = files.questions();
        assert!(matches!(questions.next(), Some(Prompt::OfferTags)));
        assert!(matches!(questions.next(), Some(Prompt::NewSong)));
        assert!(questions.next().is_none());
        drop(questions);
        assert!(files.offer().is_some());
        assert!(matches!(files.prompt(), Some(Prompt::OfferTags)));
    }

    #[test]
    fn accepting_a_format_returns_the_selected_choice_and_clears_the_question() {
        let mut files = Files::default();
        files.offer_formats(
            Ticket(1),
            Choosing {
                file: Pending::Export {
                    path: "out.chart".into(),
                },
                formats: vec![(
                    crate::test_support::FORMAT_PLUGINS[0],
                    0,
                    "selected format".to_owned(),
                )],
            },
        );
        let (choice, _) = files.choose_format(FormatId(0)).unwrap();
        assert_eq!(choice.2, "selected format");
        assert!(files.choosing().is_none());
    }

    #[test]
    fn a_busy_export_retains_its_identity_and_accepts_the_original_completion() {
        let mut files = Files::default();
        files.start_export(
            Ticket(1),
            Exporting {
                path: "/exports/first.chart".into(),
                message: "first completed".into(),
            },
            vec![],
        );
        files.start_export(
            Ticket(2),
            Exporting {
                path: "/exports/second.chart".into(),
                message: "second completed".into(),
            },
            vec![],
        );
        assert_eq!(files.export_ticket(), Some(Ticket(1)));
        assert!(!files.export_failed(Ticket(2), Path::new("/exports/second.chart")));
        assert_eq!(
            files.export_written(Ticket(1), Path::new("/exports/first.chart")),
            Some("first completed".into())
        );
    }

    #[test]
    fn new_draft_tag_read_supersedes_an_older_unconsumed_prefill() {
        let mut files = Files::default();
        let file = PathBuf::from("a.ogg");
        files.select_draft_audio(file.clone());
        files.read_draft_tags(
            &file,
            Offer {
                target: TagTarget::Draft,
                title: Some("first".to_owned()),
                artist: None,
            },
        );
        files.compare_draft_tags(true, true);
        files.read_draft_tags(
            &file,
            Offer {
                target: TagTarget::Draft,
                title: Some("second".to_owned()),
                artist: None,
            },
        );
        assert!(files.take_prefill().is_none());
        files.compare_draft_tags(true, true);
        assert_eq!(
            files.take_prefill().unwrap().title.as_deref(),
            Some("second")
        );
    }
}
