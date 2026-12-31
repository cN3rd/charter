#![expect(
    clippy::mod_module_files,
    reason = "the module and its per-concern files share one directory"
)]
//! State shared between the window and its native host.

use self::activity::TimingReport;
use self::edit::refused;
use crate::{
    Action, Answer, AudioJob, Files, InstallJob, Leaving, Playback, Prompt, Request, Settings,
    Ticket, TimingJob, Tracker,
};
use charter_audio::playback::{Analysis, AudioStatus, Loaded, OfFile};
use charter_document::{LaneIndex, Tick};
use charter_editor::editing::{fresh_timing, nudge_bpm, pattern};
use charter_editor::file_flow::SaveLocation;
use charter_editor::playback::{Mode, Rate};
use charter_editor::timing_search::{Finding, SearchResult, TimingSearch};
use charter_editor::{DeadlineAction, LayerIndex, OpenSong, Selecting, Step};
use charter_plugin::RulesetPlugin;

/// View-only work produced by a model update or host answer.
#[derive(Debug)]
pub enum Outcome {
    /// Display spectrum frames prepared for drawing.
    SpectrumReady {
        /// Audio file the frames belong to.
        file: std::path::PathBuf,
        /// Frequencies of the file.
        spectrum: std::sync::Arc<charter_audio::Spectrum>,
    },
    /// Open the timing import with the text read by the host.
    TimingFileRead(String),
    /// Display a check of the configured `FFmpeg` binary.
    FfmpegFound {
        /// The usable binary, if one was found.
        binary: Option<std::path::PathBuf>,
        /// Whether to offer installation help for the first missing check.
        offer: bool,
    },
    /// Display a check of a timing tracker binary.
    TrackerFound {
        /// Tracker that was probed.
        tracker: Tracker,
        /// The usable binary, if one was found.
        binary: Option<std::path::PathBuf>,
    },
    /// Reset the installation UI after an unsuccessful download.
    FfmpegFailed,
    /// Reset the installation UI after a successful download.
    FfmpegInstalled,
    /// Show download progress.
    FfmpegProgress(f32),
    /// Reset a tracker's installation UI after an unsuccessful download.
    TrackerInstallFailed(Tracker),
    /// Reset a tracker's installation UI after a successful download.
    TrackerInstalled(Tracker),
    /// Show a tracker release's download progress.
    TrackerInstallProgress {
        /// Tracker being downloaded.
        tracker: Tracker,
        /// Share downloaded, from zero to one.
        share: f32,
    },
    /// A layer name edit has finished and its draft needs attention.
    LayerRenamed,
    /// The chart changed and lane key state must be cleared.
    ChartOpened,
    /// A timing-window edit may need a view response.
    TimingEdited(Option<charter_editor::Refusal>),
}

mod activity;
mod artwork;
mod clipboard;
mod edit;
mod files;
mod formats;
mod playback;
pub(crate) mod recent;
mod timing;

/// One question from an activity, ordered by the session before the view handles keys.
#[derive(Debug)]
pub enum Question {
    /// Restore a previous autosave.
    Restore,
    /// Save before replacing or closing a song.
    SaveChanges,
    /// Accept audio metadata.
    OfferTags,
    /// Choose an import or export format.
    ChooseFormat {
        /// Identity of this format question.
        id: Ticket,
        /// Whether the format reads rather than writes.
        importing: bool,
    },
    /// Complete a new-song draft.
    NewSong,
    /// Allow a tracker to download model weights.
    DownloadWeights,
    /// Allow a tracker to run without a GPU.
    RunOnCpu,
    /// Decide whether to use the found timing.
    ReviewFoundTiming,
}

/// JSON representation of selected notes on the system clipboard.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct Clipped {
    /// Notes stored under a key distinct from ordinary clipboard text.
    pub charter_notes: Vec<charter_document::Object>,
}

/// Copied notes and text waiting to be sent to the host clipboard.
#[derive(Debug, Default)]
pub struct Clipboard {
    /// The notes copied last, their ticks counted from the earliest's.
    pub clip: Vec<charter_document::Object>,
    /// Text to put on the system clipboard this frame.
    pub out: Option<String>,
}

/// An open song with independent save, note-entry and paste activities.
#[expect(
    clippy::partial_pub_fields,
    reason = "the song and note entry are view-readable, but staged save and paste only transition through session actions"
)]
#[derive(Debug)]
pub struct Opened {
    /// The song, its file and its recovery bookkeeping.
    pub editing: OpenSong,
    /// Last save requested since host work was drained.
    save: SaveActivity,
    /// In-progress lane-key chord and hold placement.
    pub typing: Typing,
    /// Pending targeted clipboard paste destination and request ticket.
    paste: Option<(Tick, Ticket)>,
}

/// A save request held until the host request drain sees the latest song revision.
// ponytail: saves complete synchronously at the host; add tickets to Write/SaveAs/Saved
// if answers can arrive out of order after another song starts writing.
#[derive(Debug, Default)]
struct SaveActivity {
    /// Most recent destination requested before draining.
    staged: Option<SaveLocation>,
    /// Number of in-order save answers still due.
    outstanding: usize,
}

impl SaveActivity {
    /// Replace the previous staged destination.
    const fn stage(&mut self, location: SaveLocation) {
        self.staged = Some(location);
    }

    /// Consume a save request once after any intervening edits have finished.
    const fn take_staged(&mut self) -> Option<SaveLocation> {
        self.staged.take()
    }

    /// Await an answer after the host request has actually been queued.
    const fn dispatched(&mut self) {
        self.outstanding = self.outstanding.saturating_add(1);
    }

    /// Consume exactly one answer while a save of this song is outstanding.
    const fn answered(&mut self) -> bool {
        if let Some(remaining) = self.outstanding.checked_sub(1) {
            self.outstanding = remaining;
            true
        } else {
            false
        }
    }
}

/// Immutable recovery work for one frame; only a host answer can acknowledge its write.
#[derive(Debug)]
pub struct RecoveryPlan<'a> {
    /// The song whose bytes may need keeping.
    pub open: &'a OpenSong,
    /// User-selected recovery intervals and destinations.
    pub settings: &'a Settings,
    /// Whether a recovery file should be written or awaited.
    pub autosave: DeadlineAction,
    /// Whether a dated snapshot should be written or awaited.
    pub snapshot: DeadlineAction,
    /// Current song revision to acknowledge only if still current.
    pub revision: u64,
    /// Song identity to reject completions for an earlier open song.
    pub generation: u64,
    /// Whether either the song or its artwork has unsaved changes.
    pub dirty: bool,
}

/// One held tap, with the audio position recorded only while playing.
#[derive(Debug)]
struct HeldNote {
    /// Lane whose tap is still held.
    lane: LaneIndex,
    /// Beat-grid tick where the tap was placed.
    start: Tick,
    /// Audio moment at key down; absent outside playback.
    pressed_at: Option<charter_document::ResolvedTime>,
}

/// Editing state carried across lane-key actions and playhead answers.
#[derive(Debug, Default)]
pub struct Typing {
    /// Held notes, with their own press positions rather than parallel collections.
    held: Vec<HeldNote>,
    /// History step before the first placement of the current lane-key chord.
    chord_since: Option<usize>,
    /// A placement since the last full lane-key release triggers one auto-jump.
    placed_since_release: bool,
}

impl Typing {
    /// Whether a note is still held by any lane key.
    #[must_use]
    pub const fn is_holding(&self) -> bool {
        !self.held.is_empty()
    }

    /// Whether a chord is waiting to merge its history steps.
    #[must_use]
    pub const fn has_chord(&self) -> bool {
        self.chord_since.is_some()
    }

    /// Start collecting a chord at this history step if not already collecting one.
    const fn begin_chord(&mut self, since: usize) {
        if self.chord_since.is_none() {
            self.chord_since = Some(since);
        }
    }

    /// Merge all placements of the current chord into one undo step.
    fn finish_chord(&mut self, song: &mut charter_editor::Song) {
        if let Some(since) = self.chord_since.take() {
            song.merge_since(since);
        }
    }

    /// Remember a newly placed tap until its lane key comes up.
    fn hold(
        &mut self,
        lane: LaneIndex,
        start: Tick,
        pressed_at: Option<charter_document::ResolvedTime>,
    ) {
        self.held.push(HeldNote {
            lane,
            start,
            pressed_at,
        });
        self.placed_since_release = true;
    }

    /// A note other than a held tap was placed in this lane-key batch.
    const fn placed(&mut self) {
        self.placed_since_release = true;
    }

    /// Forget all held notes for the released lane.
    fn release_lane(&mut self, lane: LaneIndex) {
        self.held.retain(|note| note.lane != lane);
    }

    /// Whether this release needs one cursor jump when playback is stopped.
    fn release_all(&mut self, song: &mut charter_editor::Song) -> bool {
        self.finish_chord(song);
        std::mem::take(&mut self.placed_since_release)
    }

    /// Stretch all held notes to the cursor after navigation.
    fn stretch(&self, song: &mut charter_editor::Song) -> Option<String> {
        let holding: Vec<_> = self
            .held
            .iter()
            .map(|note| (note.lane, note.start))
            .collect();
        charter_editor::editing::stretch(song, &holding)
    }

    /// Grow held notes from audio time, optionally for only the released lane.
    fn grow(
        &self,
        song: &mut charter_editor::Song,
        now: charter_document::ResolvedTime,
        lane: Option<LaneIndex>,
    ) -> Option<String> {
        let active = self
            .held
            .iter()
            .filter(|note| lane.is_none_or(|lane| note.lane == lane));
        let holding: Vec<_> = active.clone().map(|note| (note.lane, note.start)).collect();
        let pressed: Vec<_> = active
            .filter_map(|note| note.pressed_at.map(|at| (note.lane, at.seconds())))
            .collect();
        charter_editor::editing::grow(song, &holding, &pressed, now)
    }
}

/// The open song, plugins, host requests, message and choices for an editing session.
#[derive(Debug, Default)]
pub struct Session {
    /// The song being edited, if any.
    open: Option<Opened>,
    /// Changes when the view must discard its per-song state.
    generation: u64,
    /// The rulesets used to check and open songs.
    plugins: &'static [&'static dyn RulesetPlugin],
    /// Work waiting for the host.
    requests: Vec<Request>,
    /// Next identity reserved for a host job.
    next_ticket: u64,
    /// Search and the only worker allowed to report its result.
    timing: activity::TimingActivity,
    /// Audio source and the only decoder allowed to report its results.
    audio: activity::AudioActivity,
    /// Current external `FFmpeg` installer.
    ffmpeg: activity::InstallActivity,
    /// Current external `beatthis-cli` installer.
    beatthis_install: activity::InstallActivity,
    /// Current external `timingator-cli` installer.
    mapperatorinator_install: activity::InstallActivity,
    /// The user-facing status or refusal message shown over the editor.
    message: Option<String>,
    /// Choices kept by the host between runs.
    settings: Settings,
    /// Pending file operations and their decisions.
    files: Files,
    /// Playback and audio host status.
    playback: Playback,
    /// Waveform and onset analysis results.
    analysis: Analysis,
    /// Decoded artwork and the previews parked alongside undo history.
    artwork: artwork::ArtworkState,
    /// Notes and outgoing text for the platform clipboard.
    clipboard: Clipboard,
    /// The timing window's grid, which a gridded metronome follows; beats until it is set.
    timing_grid: Option<charter_document::NoteValue>,
    /// Whether files dropped on the window never arrive, so messages offer choosing instead.
    no_drops: bool,
    /// What the songs page shows of each recent song.
    recent_looks: recent::RecentLooks,
}

impl Session {
    /// All pending user questions; the first owns modal input.
    pub fn questions(&self) -> impl Iterator<Item = Question> + '_ {
        let timing = match self.timing.search().phase() {
            Finding::Asking(_) => Some(Question::DownloadWeights),
            Finding::NoGpu => Some(Question::RunOnCpu),
            Finding::Review => Some(Question::ReviewFoundTiming),
            Finding::Idle | Finding::Downloading(..) | Finding::Running(_) => None,
        };
        self.files
            .questions()
            .map(|question| match question {
                Prompt::Restore => Question::Restore,
                Prompt::SaveChanges => Question::SaveChanges,
                Prompt::OfferTags => Question::OfferTags,
                Prompt::ChooseFormat { id, importing } => Question::ChooseFormat { id, importing },
                Prompt::NewSong => Question::NewSong,
            })
            .chain(timing)
    }

    /// The highest-priority question waiting for an answer.
    #[must_use]
    pub fn question(&self) -> Option<Question> {
        self.questions().next()
    }

    /// Run a fallible edit on the open song and record any refusal as the current message.
    fn edit_song(
        &mut self,
        edit: impl FnOnce(&mut charter_editor::Song) -> Result<(), charter_editor::Refusal>,
    ) {
        if let Some(song) = self.song_mut() {
            self.message = edit(song).err().map(refused);
        }
    }

    /// Run an infallible mutation on the open song when one is open.
    fn with_song(&mut self, f: impl FnOnce(&mut charter_editor::Song)) {
        if let Some(song) = self.song_mut() {
            f(song);
        }
    }

    /// Apply an action, returning view-only work it caused if any.
    #[expect(
        clippy::too_many_lines,
        reason = "single exhaustive dispatch keeps every action's routing visible without double-matching"
    )]
    pub fn update(&mut self, action: Action) -> Option<Outcome> {
        if !matches!(
            action,
            Action::Toggle(..)
                | Action::LaneUp(_)
                | Action::LanesReleased
                | Action::CheckAudio
                | Action::SetTimingGrid(_)
                | Action::EndFrame { .. }
        ) {
            self.close_chord();
        }
        self.sync_keep_notes();
        match action {
            // Persisted preferences and view-only actions.
            Action::ToggleLayerColours => {
                self.settings.colour_notes_by_layer = !self.settings.colour_notes_by_layer;
            }
            Action::ClearRecent => self.settings.recent.clear(),
            Action::ToggleSongPanel => self.settings.song_panel = !self.settings.song_panel,
            Action::ToggleMetronome => self.settings.metronome = !self.settings.metronome,
            Action::ToggleTicks => self.settings.note_ticks = !self.settings.note_ticks,
            Action::ToggleTunedLanes => self.settings.tuned_lanes = !self.settings.tuned_lanes,
            Action::ToggleFrequencies => {
                let shown = self.settings.waveform && self.settings.frequencies;
                self.settings.frequencies = !shown;
                self.settings.waveform = true;
            }
            Action::SetVolumes(volumes) => self.settings.volumes = volumes,
            Action::SetLaneWidth(width) => self.settings.lane_width = width,
            Action::LookAtRecent => self.look_at_recent(),
            Action::RetryRecent(path) => self.retry_recent(&path),
            Action::ZoomBy(_)
            | Action::Settings
            | Action::Calibrate
            | Action::ShowSync
            | Action::ShowImport
            | Action::AskResetTiming
            | Action::ToggleSync
            | Action::Help
            | Action::About
            | Action::Select(None, Selecting::Add | Selecting::Subtract) => {}

            // File flows, dialogs and host requests.
            Action::OpenDemo => self.open_demo(),
            Action::NewSong => self.files.start_draft(),
            Action::CancelNewSong => {
                self.files.cancel_draft();
                self.artwork.embedded = None;
            }
            Action::CreateSong { ruleset, song } => self.create_song(&ruleset, &song),
            Action::AnswerSaveChanges(choice) => self.answer_save_changes(choice),
            Action::AnswerRestore(restore) => self.answer_restore(restore),
            Action::ReviewDraftTags { blank, differs } => self.review_draft_tags(blank, differs),
            Action::AcceptTags => self.accept_tags(),
            Action::DismissTags => self.files.dismiss_offer(),
            Action::ImportSong => self.ask_import(),
            Action::ExportSong => self.ask_export(),
            Action::ChooseFormat(choice) => self.choose_format(choice),
            Action::CancelFormat => self.files.cancel_format(),
            Action::Open => self.request(Request::Open),
            Action::OpenRecent(path) => self.request(Request::OpenPath { path }),
            Action::Save => {
                if let Some(open) = self.open.as_mut() {
                    open.save.stage(SaveLocation::InPlace);
                }
            }
            Action::SaveAs => {
                if let Some(open) = self.open.as_mut() {
                    open.save.stage(SaveLocation::Elsewhere);
                }
            }
            Action::ChooseTimingFile => self.request(Request::ChooseTimingFile),
            Action::CancelTiming => self.timing.cancel(),
            Action::ChooseAudio => self.request(Request::ChooseAudio),
            Action::ChooseArtwork => self.request(Request::ChooseArtwork),
            Action::ChooseSnapshotFolder => self.request(Request::ChooseSnapshotFolder),
            Action::ChooseFfmpeg => self.request(Request::ChooseFfmpeg),
            Action::ChooseTracker(tracker) => self.request(Request::ChooseTracker { tracker }),
            Action::Preview(clicks) => self.request(Request::Preview {
                clicks,
                volumes: self.settings.volumes,
            }),
            Action::Message(text) => self.message = Some(text),
            Action::DismissMessage => self.message = None,
            Action::SetTimingGrid(grid) => self.timing_grid = Some(grid),
            Action::EndFrame {
                cursor_before,
                pointer_down,
            } => {
                self.finish_frame_transport(cursor_before, pointer_down);
                self.follow_artwork();
            }
            Action::ReviewFoundTiming(use_it) => self.review_found_timing(use_it),
            Action::AnswerWeights(accept) => self.answer_weights(accept),
            Action::AnswerCpu(accept) => self.answer_cpu(accept),
            Action::InstallFfmpeg => {
                if self.ffmpeg.ticket().is_none() {
                    let ticket = self.mint_ticket();
                    self.ffmpeg.start(ticket);
                    self.request(Request::InstallFfmpeg { ticket });
                }
            }
            Action::InstallTracker(tracker) => {
                if self.tracker_install(tracker).ticket().is_none() {
                    let ticket = self.mint_ticket();
                    self.tracker_install_mut(tracker).start(ticket);
                    self.request(Request::InstallTracker { ticket, tracker });
                }
            }
            Action::ReplaceSettings(settings) => {
                if self.settings.ffmpeg_path != settings.ffmpeg_path {
                    self.ffmpeg.cancel();
                }
                if self.settings.beatthis_path != settings.beatthis_path {
                    self.beatthis_install.cancel();
                }
                if self.settings.mapperatorinator_path != settings.mapperatorinator_path {
                    self.mapperatorinator_install.cancel();
                }
                self.settings = *settings;
            }
            Action::CloseRequested => self.close_requested(),
            Action::CloseSent => self.files.close_sent(),
            Action::CheckAudio => self.forget_stale_audio(),
            Action::Here(tick, action) => {
                if let Some(was) = self.song().map(charter_editor::Song::cursor) {
                    self.with_song(|song| song.jump_to(tick));
                    let outcome = self.update(*action);
                    self.with_song(|song| song.jump_to(was));
                    return outcome;
                }
            }
            Action::PasteHere(tick) => {
                if self.open.is_some() {
                    let ticket = self.mint_ticket();
                    if let Some(open) = self.open.as_mut() {
                        open.paste = Some((tick, ticket));
                    }
                    self.request(Request::ReadClipboard { ticket });
                }
            }

            // Lane-key entry, undo/redo and direct placement.
            Action::Move(step) => self.move_cursor(step, false),
            Action::MoveMeasure(step) => self.move_cursor(step, true),
            Action::FinerSnap => self.with_song(charter_editor::Song::finer_snap),
            Action::CoarserSnap => self.with_song(charter_editor::Song::coarser_snap),
            Action::Toggle(lane, note) => self.toggle_lane(lane, note),
            Action::LaneUp(lane) => self.lane_up(lane),
            Action::LanesReleased => self.lanes_released(),
            Action::Undo => {
                if let Some(open) = self.open.as_mut() {
                    open.typing = Typing::default();
                    self.message = open.editing.song.undo().err().map(refused);
                }
            }
            Action::Redo => {
                if let Some(open) = self.open.as_mut() {
                    open.typing = Typing::default();
                    self.message = open.editing.song.redo().err().map(refused);
                }
            }
            Action::Place { tick, lane, note } => {
                self.edit_song(|song| song.toggle(tick, lane, note.kind()).map(|_| ()));
            }
            Action::Stretch { lane, from, to } => {
                self.edit_song(|song| song.stretch(lane, from, to));
            }

            // Transport and playback speed.
            Action::TogglePlay => self.toggle_play(),
            Action::Audition(from) => self.start(from, Mode::Audition),
            Action::PlaySnippet(side) => self.play_snippet(side),
            Action::Loop { from, to } => self.toggle_loop(from, to),
            Action::MuteMetronome(muted) => {
                self.playback.muted = muted;
                if self.playback.is_playing() {
                    self.replay();
                }
            }
            Action::NudgeRate(step) => self.set_playback_rate(self.playback.rate().by(step)),
            Action::SetRate(factor) => self.set_playback_rate(Rate::of(factor)),
            Action::ToggleRate => {
                let rate = self
                    .playback
                    .toggle_rate(Rate::of(self.settings.rate_b.factor()));
                self.set_playback_rate(rate);
            }

            // Clipboard and selected-note edits.
            Action::Copy => self.copy(),
            Action::Cut => self.cut(),
            Action::Paste(text) => {
                if let Some(open) = self.open.as_mut() {
                    open.paste = None;
                }
                self.paste(text.as_deref(), None);
            }
            Action::Duplicate => self.duplicate(),
            Action::ShiftSelection { snaps, lanes } => self.shift_selection(snaps, lanes),
            Action::DeleteSelection => self.edit_song(charter_editor::Song::delete_selection),
            Action::Mirror => self.edit_song(charter_editor::Song::mirror_selection),
            Action::Quantize => self.edit_song(charter_editor::Song::quantize_selection),
            Action::ChangeNotes(change) => self.edit_song(|song| song.change_selection(change)),
            Action::Pattern {
                steps,
                per_beat,
                lane,
            } => {
                if let Some(song) = self.song_mut() {
                    self.message = pattern(song, steps, per_beat, lane);
                }
            }
            Action::ResizeNotes(step) => self.edit_song(|song| song.resize_notes(step)),
            Action::MoveSelection { ticks, lanes } => {
                self.edit_song(|song| song.move_selection(ticks, lanes));
            }

            // Layers and chart switching.
            Action::AddLayer => self.edit_song(charter_editor::Song::add_layer),
            Action::SetActiveLayer(index) => self.with_song(|song| song.set_active_layer(index)),
            Action::StepLayer(step) => self.with_song(|song| {
                let active = song.active_layer();
                song.set_active_layer(LayerIndex::new(match step {
                    Step::Earlier => active.get().saturating_sub(1),
                    Step::Later => active.get().saturating_add(1),
                }));
            }),
            Action::MoveSelectionToLayer(index) => {
                self.edit_song(|song| song.move_selection_to_layer(index));
            }
            Action::SelectLayer(index) => self.with_song(|song| song.select_layer(index)),
            Action::SetLayerView(index, view) => {
                self.edit_song(|song| song.set_layer_view(index, view));
            }
            Action::SoloLayer(index) => self.edit_song(|song| song.solo_layer(index)),
            Action::SetLayerLocked(index, locked) => {
                self.edit_song(|song| song.set_layer_locked(index, locked));
            }
            Action::RecolourLayer(index, colour) => {
                self.edit_song(|song| song.recolour_layer(index, colour));
            }
            Action::RenameLayer(index, name) => {
                if let Some(song) = self.song_mut() {
                    self.message = song.rename_layer(index, &name).err().map(refused);
                    return Some(Outcome::LayerRenamed);
                }
            }
            Action::MoveLayer { from, to } => self.edit_song(|song| song.move_layer(from, to)),
            Action::MergeActiveLayer => self.edit_song(|song| {
                let active = song.active_layer();
                song.merge_layer_down(active)
            }),
            Action::MergeLayer(index) => self.edit_song(|song| song.merge_layer_down(index)),
            Action::DeleteLayer(index, notes) => {
                self.edit_song(|song| song.delete_layer(index, notes));
            }
            Action::CopyLayerToChart { layer, chart } => {
                if let Some(song) = self.song_mut() {
                    self.message = match song.copy_layer_to_chart(layer, chart) {
                        Ok(0) => None,
                        Ok(skipped) => Some(format!("{skipped} overlapping notes skipped")),
                        Err(why) => Some(refused(why)),
                    };
                }
            }
            Action::ToggleActiveLayerView => self.toggle_active_layer_view(),
            Action::OpenChart(index) => {
                if let Some(open) = self.open.as_mut() {
                    open.editing.song.open_chart(index);
                    open.typing = Typing::default();
                    self.message = None;
                    return Some(Outcome::ChartOpened);
                }
            }

            // Cursor jumps and selection.
            Action::JumpTo(tick) => self.with_song(|song| song.jump_to(tick)),
            Action::JumpEnd => self.with_song(|song| song.jump_to(song.end())),
            Action::JumpSection(step) => self.with_song(|song| {
                if let Some(tick) = song.section_from(step) {
                    song.jump_to(tick);
                }
            }),
            Action::Select(Some(note), how) => self.with_song(|song| song.select([note], how)),
            Action::Select(None, Selecting::Replace) | Action::ClearSelection => {
                self.with_song(charter_editor::Song::clear_selection);
            }
            Action::SelectBetween {
                from_tick,
                to_tick,
                from_lane,
                to_lane,
                how,
            } => self.with_song(|song| {
                song.select_between(from_tick..=to_tick, from_lane..=to_lane, how);
            }),
            Action::SelectAll => self.with_song(charter_editor::Song::select_all),
            Action::SelectLane(lane) => self.with_song(|song| {
                song.select_between(
                    Tick::new(i32::MIN)..=Tick::new(i32::MAX),
                    lane..=lane,
                    Selecting::Replace,
                );
            }),

            // Timing, metadata, settings and markers.
            Action::FindTiming(tracker) => self.find_timing(tracker),
            Action::Timing(edit) => {
                if let Some(song) = self.song_mut() {
                    let refusal = edit.apply(song).err();
                    if refusal.is_none() && matches!(self.playback.mode(), Some(Mode::Loop(..))) {
                        self.replay();
                    }
                    return Some(Outcome::TimingEdited(refusal));
                }
            }
            Action::SetBpmAt(tick, bpm) => self.edit_song(|song| song.set_bpm_at(tick, bpm)),
            Action::MovePointTo(tick, seconds) => {
                self.edit_song(|song| song.move_point_to(tick, seconds));
            }
            Action::SetMetadata(metadata) => self.edit_song(|song| song.set_metadata(*metadata)),
            Action::SetSetting { scope, key, value } => {
                self.edit_song(|song| song.set_setting(scope, &key, value));
            }
            Action::SetMeterAt(tick, meter) => {
                self.edit_song(|song| song.set_meter_at(tick, meter));
            }
            Action::RemoveTimingAt(tick) => self.edit_song(|song| song.remove_timing_at(tick)),
            Action::SetOffset(offset) => self.edit_song(|song| song.set_offset(offset)),
            Action::AddBpm => self.edit_song(charter_editor::Song::add_bpm_change),
            Action::ImportTiming(timing) => self.edit_song(|song| song.replace_timing(*timing)),
            Action::ResetTiming => self.edit_song(|song| song.replace_timing(fresh_timing())),
            Action::NudgeOffset(by) => self.nudge_offset(by),
            Action::MoveTiming { from, to } => {
                self.edit_song(|song| song.move_timing_at(from, to));
            }
            Action::MoveMarker { key, to } => self.edit_song(|song| song.move_marker(&key, to)),
            Action::ToggleBookmark => self.edit_song(charter_editor::Song::toggle_bookmark),
            Action::NudgeBpm(by) => {
                if let Some(song) = self.song_mut() {
                    self.message = nudge_bpm(song, by);
                }
            }
            Action::SetSection(text) => self.edit_song(|song| song.set_section(&text)),
            Action::RemoveMarker(key) => self.edit_song(|song| song.remove_marker(&key)),
        }
        None
    }

    /// Apply a host answer, returning view-only work it caused if any.
    #[expect(
        clippy::too_many_lines,
        reason = "exhaustive host-answer dispatch keeps each activity's routing visible"
    )]
    pub fn answer(&mut self, answer: Answer) -> Option<Outcome> {
        match answer {
            Answer::ClipboardRead { ticket, text } => {
                if let Some((at, _)) = self
                    .open
                    .as_mut()
                    .and_then(|open| open.paste.take_if(|(_, expected)| *expected == ticket))
                {
                    self.close_chord();
                    self.paste(text.as_deref().filter(|text| !text.is_empty()), Some(at));
                }
            }
            Answer::Timing { ticket, result } => self.answer_timing(ticket, result),
            Answer::Audio { ticket, result } => {
                if !self.audio.accepts(ticket) {
                    return None;
                }
                return self.answer_audio(result);
            }
            Answer::Ffmpeg { ticket, result } => {
                if !self.ffmpeg.accept(
                    ticket,
                    matches!(
                        result,
                        InstallJob::Failed { .. } | InstallJob::Installed { .. }
                    ),
                ) {
                    return None;
                }
                return Some(self.answer_ffmpeg(result));
            }
            Answer::TrackerInstall {
                ticket,
                tracker,
                result,
            } => {
                if !self.tracker_install_mut(tracker).accept(
                    ticket,
                    matches!(
                        result,
                        InstallJob::Failed { .. } | InstallJob::Installed { .. }
                    ),
                ) {
                    return None;
                }
                return Some(self.answer_tracker_install(tracker, result));
            }
            Answer::Opened { path, bytes } => self.open_bytes(&path, &bytes),
            Answer::Looked { path, bytes } => self.looked(path, bytes),
            Answer::OpenedDemo => self.open_demo(),
            Answer::UsedAudio { file } => self.use_audio(&file),
            Answer::TagsRead {
                file,
                title,
                artist,
            } => self.tags_read(&file, title, artist),
            Answer::ImportedSong {
                path,
                bytes,
                companions,
            } => {
                self.import_song(&path, bytes, companions);
            }
            Answer::ExportedSong { path } => self.export_song(&path),
            Answer::ExportWritten { ticket, path } => self.export_written(ticket, &path),
            Answer::ExportFailed { ticket, path, why } => self.export_failed(ticket, &path, &why),
            Answer::Autosaved {
                generation,
                revision,
            } => self.recovery_written(generation, revision, false),
            Answer::Snapshotted {
                generation,
                revision,
            } => self.recovery_written(generation, revision, true),
            Answer::PlaybackFailed { file, why } => {
                self.message = Some(format!("{} cannot play: {why}", file.display()));
                self.playback.audio = Some(AudioStatus {
                    file,
                    loaded: Loaded::Failed,
                });
            }
            Answer::AudioNotCopied { why } => {
                self.message = Some(format!("Audio not copied: {why}"));
            }
            Answer::PlaybackEnded => {
                self.playback.stop();
            }
            Answer::UsedFfmpegPath { path } => self.use_ffmpeg_path(&path),
            Answer::UsedTrackerPath { tracker, path } => self.use_tracker_path(tracker, &path),
            Answer::Saved(result) => self.saved(&result),
            Answer::Playhead(seconds) => self.answer_playhead(seconds),
            Answer::TimingFileFailed { why } => {
                self.message = Some(format!("Could not read the timing: {why}"));
            }
            Answer::Failed { why } => self.message = Some(why),
            Answer::Refused {
                path,
                why,
                not_found,
            } => self.refuse(&path, &why, not_found),
            Answer::UsedSnapshotFolder { folder } => {
                self.settings.snapshot_folder = Some(folder);
                self.settings.snapshots_in_folder = true;
            }
            Answer::Recovered { kept } => self.recover(*kept),
            Answer::UsedArtwork { file, picture } => self.use_artwork(&file, picture),
            Answer::ArtworkRipped { file, cover } => self.artwork_ripped(&file, cover),
            Answer::ArtworkEmbedded {
                file,
                extension,
                picture,
            } => {
                self.artwork_embedded(&file, &extension, picture);
            }
            Answer::ArtworkRead { file, picture } => self.artwork_read(&file, picture),
            Answer::ArtworkRestored { picture } => self.artwork_restored(picture),
            Answer::TimingFileRead { text } => return Some(Outcome::TimingFileRead(text)),
            Answer::FfmpegFound { binary } => {
                let offer = binary.is_none() && self.offer_ffmpeg_if_new();
                return Some(Outcome::FfmpegFound { binary, offer });
            }
            Answer::TrackerFound { tracker, binary } => {
                return Some(Outcome::TrackerFound { tracker, binary });
            }
        }
        None
    }

    /// Apply a current timing worker's progress or result.
    fn answer_timing(&mut self, ticket: Ticket, result: TimingJob) {
        let open = self.open.as_ref().and_then(|open| {
            open.editing
                .audio_file()
                .map(|file| (file, open.editing.song.document().ticks_per_beat))
        });
        match self.timing.report(
            ticket,
            result,
            open.as_ref()
                .map(|(file, resolution)| (file.as_path(), *resolution)),
            self.open.is_some(),
        ) {
            Some(TimingReport::Found(SearchResult::Mismatch)) => {
                self.message = Some(
                    "The timing found no longer fits the open song, so it was not used".into(),
                );
            }
            Some(TimingReport::Found(SearchResult::Review)) => self.message = None,
            Some(TimingReport::Found(SearchResult::Failed(why))) => {
                self.message = Some(format!("No timing found: {why}"));
            }
            Some(TimingReport::Refused(why)) => {
                self.message = Some(format!("Finding the timing was refused: {why}"));
            }
            Some(TimingReport::Found(SearchResult::Ignored)) | None => {}
        }
    }

    /// Apply a current decoder's audio and analysis.
    fn answer_audio(&mut self, result: AudioJob) -> Option<Outcome> {
        match result {
            AudioJob::Ready { file, seconds } => {
                self.playback.audio = Some(AudioStatus {
                    file,
                    loaded: Loaded::Ready(seconds),
                });
            }
            AudioJob::Failed { file, why } => {
                self.message = Some(format!("{} cannot play: {why}", file.display()));
                self.playback.audio = Some(AudioStatus {
                    file,
                    loaded: Loaded::Failed,
                });
            }
            AudioJob::WaveformReady { file, peaks } => {
                self.analysis.waveform = Some(OfFile { file, value: peaks });
            }
            AudioJob::SpectrumReady { file, spectrum } => {
                return Some(Outcome::SpectrumReady { file, spectrum });
            }
            AudioJob::OnsetsReady { file, onsets } => {
                self.analysis.onsets = Some(OfFile {
                    file,
                    value: onsets,
                });
            }
        }
        None
    }

    /// Apply progress or a result from the current `FFmpeg` installation.
    fn answer_ffmpeg(&mut self, result: InstallJob) -> Outcome {
        match result {
            InstallJob::Failed { why } => {
                self.message = Some(format!("ffmpeg did not install: {why}"));
                Outcome::FfmpegFailed
            }
            InstallJob::Installed { path } => {
                self.use_ffmpeg_path(&path);
                Outcome::FfmpegInstalled
            }
            InstallJob::Progress(share) => Outcome::FfmpegProgress(share),
        }
    }

    /// Apply progress or a result from a standalone tracker installation.
    fn answer_tracker_install(&mut self, tracker: Tracker, result: InstallJob) -> Outcome {
        let name = match tracker {
            Tracker::BeatThis => "beatthis-cli",
            Tracker::Mapperatorinator => "timingator-cli",
        };
        match result {
            InstallJob::Failed { why } => {
                self.message = Some(format!("{name} did not install: {why}"));
                Outcome::TrackerInstallFailed(tracker)
            }
            InstallJob::Installed { path } => {
                self.use_tracker_path(tracker, &path);
                Outcome::TrackerInstalled(tracker)
            }
            InstallJob::Progress(share) => Outcome::TrackerInstallProgress { tracker, share },
        }
    }

    /// The installation activity for `tracker`.
    const fn tracker_install(&self, tracker: Tracker) -> &activity::InstallActivity {
        match tracker {
            Tracker::BeatThis => &self.beatthis_install,
            Tracker::Mapperatorinator => &self.mapperatorinator_install,
        }
    }

    /// Mutable installation activity for `tracker`.
    const fn tracker_install_mut(&mut self, tracker: Tracker) -> &mut activity::InstallActivity {
        match tracker {
            Tracker::BeatThis => &mut self.beatthis_install,
            Tracker::Mapperatorinator => &mut self.mapperatorinator_install,
        }
    }

    /// The identity of the currently installed song.
    #[must_use]
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// The open song and pending save.
    #[must_use]
    pub const fn opened(&self) -> Option<&Opened> {
        self.open.as_ref()
    }

    /// The open song and pending save to edit.
    pub(crate) const fn opened_mut(&mut self) -> Option<&mut Opened> {
        self.open.as_mut()
    }

    /// The active song, if any.
    #[must_use]
    pub fn song(&self) -> Option<&charter_editor::Song> {
        self.open.as_ref().map(|open| &open.editing.song)
    }

    /// Audio selected by the song, resolved relative to its project file.
    #[must_use]
    pub fn audio_file(&self) -> Option<std::path::PathBuf> {
        self.opened()?.editing.audio_file()
    }

    /// The active song to edit, if any.
    pub(crate) fn song_mut(&mut self) -> Option<&mut charter_editor::Song> {
        self.open.as_mut().map(|open| &mut open.editing.song)
    }

    /// Edit the song while borrowing the copied notes without duplicating them.
    fn song_and_clipboard(&mut self) -> Option<(&mut charter_editor::Song, &Clipboard)> {
        Some((&mut self.open.as_mut()?.editing.song, &self.clipboard))
    }

    /// The song and save intervals needed for recovery, without mutable access to the song.
    #[must_use]
    pub fn recovery(&self) -> Option<(&OpenSong, &Settings)> {
        if self.files.leaving() != Leaving::Staying || self.files.restoring().is_some() {
            return None;
        }
        Some((&self.open.as_ref()?.editing, &self.settings))
    }

    /// Plan the next recovery write without giving the host mutable access to the song.
    pub fn recovery_plan(&mut self, now: f64) -> Option<RecoveryPlan<'_>> {
        if self.files.leaving() != Leaving::Staying || self.files.restoring().is_some() {
            return None;
        }
        let open = &mut self.open.as_mut()?.editing;
        let revision = open.song.revision();
        let dirty = open.song.is_modified()
            || open
                .artwork
                .current
                .as_ref()
                .and_then(charter_editor::artwork::Artwork::unsaved)
                .is_some();
        let autosave = if dirty {
            open.edits
                .check(now, revision, self.settings.autosave_after())
        } else {
            open.edits.forget();
            DeadlineAction::Idle
        };
        let snapshot = open
            .snapshots
            .check(now, revision, self.settings.snapshot_after());
        Some(RecoveryPlan {
            open,
            settings: &self.settings,
            autosave,
            snapshot,
            revision,
            generation: self.generation,
            dirty,
        })
    }

    /// Acknowledge only a write that still belongs to this song and revision.
    const fn recovery_written(&mut self, generation: u64, revision: u64, snapshot: bool) {
        if self.generation != generation {
            return;
        }
        let Some(open) = self.open.as_mut() else {
            return;
        };
        if open.editing.song.revision() != revision {
            return;
        }
        if snapshot {
            open.editing.snapshots.wrote(revision);
        } else {
            open.editing.edits.wrote(revision);
        }
    }

    /// Replace the song and invalidate its old view state.
    pub(crate) fn install(&mut self, editing: OpenSong) {
        self.files.cancel_export();
        self.timing.song_replaced();
        self.audio = activity::AudioActivity::default();
        self.open = Some(Opened {
            editing,
            save: SaveActivity::default(),
            typing: Typing::default(),
            paste: None,
        });
        self.generation = self.generation.wrapping_add(1);
        let embedded = self.artwork.embedded.take();
        self.artwork = artwork::ArtworkState {
            embedded,
            ..artwork::ArtworkState::default()
        };
    }

    /// Reserve a distinct identity even when a new song uses the same audio path.
    pub(crate) const fn mint_ticket(&mut self) -> Ticket {
        self.next_ticket = self.next_ticket.wrapping_add(1);
        Ticket(self.next_ticket)
    }

    /// The search the host may still report.
    #[must_use]
    pub const fn timing_ticket(&self) -> Option<Ticket> {
        self.timing.ticket()
    }

    /// The audio load the host may still report.
    #[must_use]
    pub const fn audio_ticket(&self) -> Option<Ticket> {
        self.audio.ticket()
    }

    /// The proactive clipboard read still allowed to complete a targeted paste.
    #[must_use]
    pub const fn clipboard_ticket(&self) -> Option<Ticket> {
        match &self.open {
            Some(Opened {
                paste: Some((_, ticket)),
                ..
            }) => Some(*ticket),
            Some(Opened { paste: None, .. }) | None => None,
        }
    }

    /// The installation the host may still report.
    #[must_use]
    pub const fn ffmpeg_ticket(&self) -> Option<Ticket> {
        self.ffmpeg.ticket()
    }

    /// The standalone tracker installation the host may still report.
    #[must_use]
    pub const fn tracker_install_ticket(&self, tracker: Tracker) -> Option<Ticket> {
        self.tracker_install(tracker).ticket()
    }

    /// The export the host may still report.
    #[must_use]
    pub const fn export_ticket(&self) -> Option<Ticket> {
        self.files.export_ticket()
    }

    /// This session for a window where dropped files never arrive, as under Wayland, which
    /// winit does not take drops from yet: messages offer choosing files instead.
    #[must_use]
    pub fn without_file_drops(self) -> Self {
        Self {
            no_drops: true,
            ..self
        }
    }

    /// Whether files dropped on the window never arrive.
    #[must_use]
    pub const fn no_drops(&self) -> bool {
        self.no_drops
    }

    /// The timing window's grid, once the view has reported one.
    #[must_use]
    pub const fn timing_grid(&self) -> Option<charter_document::NoteValue> {
        self.timing_grid
    }

    /// Create a session with these ruleset plugins.
    #[must_use]
    pub fn new(plugins: &'static [&'static dyn RulesetPlugin]) -> Self {
        Self {
            plugins,
            ..Self::default()
        }
    }

    /// The plugins used to check and open songs.
    #[must_use]
    pub const fn plugins(&self) -> &'static [&'static dyn RulesetPlugin] {
        self.plugins
    }

    /// Queue work for the host.
    pub(crate) fn request(&mut self, request: Request) {
        self.requests.push(request);
    }

    /// Remember the host's selected or newly installed `FFmpeg` binary.
    pub(crate) fn use_ffmpeg_path(&mut self, path: &std::path::Path) {
        self.ffmpeg.cancel();
        self.settings.ffmpeg_path = path.to_string_lossy().into_owned();
    }

    /// Remember the host's selected or newly installed standalone tracker binary.
    pub(crate) fn use_tracker_path(&mut self, tracker: Tracker, path: &std::path::Path) {
        self.tracker_install_mut(tracker).cancel();
        self.settings
            .set_tracker_path(tracker, path.to_string_lossy().into_owned());
    }

    /// Mark the first missing `FFmpeg` check as offered to the user.
    pub(crate) const fn offer_ffmpeg_if_new(&mut self) -> bool {
        if self.settings.ffmpeg_offered {
            return false;
        }
        self.settings.ffmpeg_offered = true;
        true
    }

    /// Synchronize artwork and flush pending saves, then take host requests in insertion order.
    ///
    /// A save requested by [`Action::Save`] or [`Action::SaveAs`] is coalesced until this
    /// drain. Edits made after the save action but before the drain are included; the last
    /// save destination wins. Draining again without new work emits no duplicate requests.
    /// Callers need not send [`Action::EndFrame`] to save a song.
    pub fn take_requests(&mut self) -> Vec<Request> {
        self.follow_artwork();
        self.flush_save();
        std::mem::take(&mut self.requests)
    }

    /// Take text waiting for the host clipboard.
    pub const fn take_clipboard_text(&mut self) -> Option<String> {
        self.clipboard.out.take()
    }

    /// Take tags waiting to fill the new-song draft.
    pub fn take_prefill(&mut self) -> Option<crate::Offer> {
        self.files.take_prefill()
    }

    /// Pending file choices and prompts.
    #[must_use]
    pub const fn files(&self) -> &Files {
        &self.files
    }

    /// Audio device and transport state.
    #[must_use]
    pub const fn playback(&self) -> &Playback {
        &self.playback
    }

    /// Waveform and onset analysis.
    #[must_use]
    pub const fn analysis(&self) -> &Analysis {
        &self.analysis
    }

    /// Automatic timing search state.
    #[must_use]
    pub const fn search(&self) -> &TimingSearch {
        self.timing.search()
    }

    /// Copied notes and outgoing clipboard text.
    #[must_use]
    pub const fn clipboard(&self) -> &Clipboard {
        &self.clipboard
    }

    /// The current user-facing message.
    #[must_use]
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// The persisted editor choices.
    #[must_use]
    pub const fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Use choices restored by the host.
    #[must_use]
    pub fn with_settings(self, settings: Settings) -> Self {
        Self { settings, ..self }
    }

    /// Use the host's data folder for open-song file flows.
    #[must_use]
    pub fn with_data_folder(mut self, folder: Option<std::path::PathBuf>) -> Self {
        self.files.set_data_folder(folder);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LaneWidth;
    use charter_audio::playback::Loaded;
    use charter_editor::Song;
    use charter_editor::timing_search::{Finding, Tracker};
    use charter_stepmania::demo;
    use std::path::PathBuf;

    #[test]
    fn queued_saves_accept_each_answer_and_retain_the_next_destination() {
        let mut save = SaveActivity::default();
        save.stage(SaveLocation::InPlace);
        assert_eq!(save.take_staged(), Some(SaveLocation::InPlace));
        save.dispatched();
        save.stage(SaveLocation::Elsewhere);
        assert_eq!(save.take_staged(), Some(SaveLocation::Elsewhere));
        save.dispatched();
        save.stage(SaveLocation::InPlace);
        assert!(save.answered());
        assert!(save.answered());
        assert!(!save.answered());
        assert_eq!(save.take_staged(), Some(SaveLocation::InPlace));
    }

    #[test]
    fn preview_plays_at_the_users_volumes() {
        let mut session = Session::default();
        session.settings.volumes.metronome = charter_audio::Gain::from(0.25);
        let clicks = vec![(
            0.0,
            charter_audio::Tone::Beat(charter_audio::Kit::default()),
        )];
        assert!(session.update(Action::Preview(clicks.clone())).is_none());
        assert_eq!(
            session.take_requests(),
            [Request::Preview {
                clicks,
                volumes: session.settings.volumes,
            }]
        );
    }

    #[test]
    fn a_message_shows_until_dismissed() {
        let mut session = Session::default();
        assert!(session.update(Action::Message("no".into())).is_none());
        assert_eq!(session.message(), Some("no"));
        assert!(session.update(Action::DismissMessage).is_none());
        assert_eq!(session.message(), None);
    }

    #[test]
    fn audio_answers_update_load_state_and_report_failure() {
        let mut session = Session::default();
        let ticket = session.mint_ticket();
        session.audio.select(Some(PathBuf::from("a.ogg")), ticket);
        let file = PathBuf::from("song.ogg");
        assert!(
            session
                .answer(Answer::Audio {
                    ticket,
                    result: AudioJob::Ready {
                        file: file.clone(),
                        seconds: 3.5,
                    },
                })
                .is_none()
        );
        let status = session.playback.audio.as_ref().unwrap();
        assert_eq!(status.file, file);
        assert!(matches!(status.loaded, Loaded::Ready(3.5)));
        assert!(
            session
                .answer(Answer::Audio {
                    ticket,
                    result: AudioJob::Failed {
                        file,
                        why: "bad audio".into(),
                    },
                })
                .is_none()
        );
        assert!(matches!(
            session.playback.audio.as_ref().unwrap().loaded,
            Loaded::Failed
        ));
        assert_eq!(session.message(), Some("song.ogg cannot play: bad audio"));
    }

    #[test]
    fn playback_end_answer_stops_playback_without_host_request() {
        let mut session = Session::default();
        session.playback.start(
            Mode::Cursor,
            charter_audio::playback::PlayedAudio {
                volumes: session.settings.volumes,
                mixed_clicks: false,
            },
            false,
            crate::Sounds::of(&session.settings),
        );
        assert!(session.answer(Answer::PlaybackEnded).is_none());
        assert!(!session.playback.is_playing());
        assert!(session.take_requests().is_empty());
    }

    #[test]
    fn timing_answers_ignore_cancelled_results_and_report_live_failures() {
        let mut session = Session::default();
        let file = PathBuf::from("demo.ogg");
        session.install(OpenSong::new(
            Song::new(demo::song(), &[]),
            None,
            Some(file),
        ));
        session.update(Action::FindTiming(Tracker::BeatThis));
        let first = session.take_requests();
        let [Request::FindTiming { ticket: old, .. }] = first.as_slice() else {
            panic!("expected search");
        };
        session.update(Action::CancelTiming);
        assert!(
            session
                .answer(Answer::Timing {
                    ticket: *old,
                    result: TimingJob::Found(Err("late".into())),
                })
                .is_none()
        );
        assert_eq!(session.message(), None);
        assert_eq!(session.search().phase(), Finding::Idle);
        session.update(Action::FindTiming(Tracker::BeatThis));
        let second = session.take_requests();
        let [
            Request::FindTiming {
                ticket: current, ..
            },
        ] = second.as_slice()
        else {
            panic!("expected next search");
        };
        assert!(
            session
                .answer(Answer::Timing {
                    ticket: *current,
                    result: TimingJob::Found(Err("no beats".into())),
                })
                .is_none()
        );
        assert_eq!(session.message(), Some("No timing found: no beats"));
    }

    #[test]
    fn a_superseded_timing_answer_cannot_replace_the_current_search() {
        let mut session = Session::default();
        let file = PathBuf::from("demo.ogg");
        session.install(OpenSong::new(
            Song::new(demo::song(), &[]),
            None,
            Some(file),
        ));
        session.update(Action::FindTiming(Tracker::BeatThis));
        let first = session.take_requests();
        let [Request::FindTiming { ticket: old, .. }] = first.as_slice() else {
            panic!("expected first search");
        };
        session.update(Action::CancelTiming);
        session.update(Action::FindTiming(Tracker::BeatThis));
        let second = session.take_requests();
        let [
            Request::FindTiming {
                ticket: current, ..
            },
        ] = second.as_slice()
        else {
            panic!("expected replacement search");
        };
        assert_ne!(old, current);
        session.answer(Answer::Timing {
            ticket: *old,
            result: TimingJob::Found(Err("late".into())),
        });
        assert_eq!(session.search().phase(), Finding::Running(None));
        assert_eq!(session.message(), None);
        session.answer(Answer::Timing {
            ticket: *current,
            result: TimingJob::Found(Err("current".into())),
        });
        assert_eq!(session.message(), Some("No timing found: current"));
    }

    #[test]
    fn a_reopened_song_rejects_audio_from_the_old_load_even_at_the_same_path() {
        let mut session = Session::default();
        let reopen = |model: &mut Session| {
            model.install(OpenSong::new(
                Song::new(demo::song(), &[]),
                None,
                Some(PathBuf::from("demo.ogg")),
            ));
            model.update(Action::CheckAudio);
            let requests = model.take_requests();
            let [Request::LoadAudio { ticket, .. }] = requests.as_slice() else {
                panic!("expected audio load");
            };
            *ticket
        };
        let old = reopen(&mut session);
        let current = reopen(&mut session);
        session.answer(Answer::Audio {
            ticket: old,
            result: AudioJob::Ready {
                file: PathBuf::from("demo.ogg"),
                seconds: 2.0,
            },
        });
        assert!(session.playback.audio.is_none());
        session.answer(Answer::Audio {
            ticket: current,
            result: AudioJob::Ready {
                file: PathBuf::from("demo.ogg"),
                seconds: 3.0,
            },
        });
        assert!(matches!(
            session.playback.audio.as_ref().map(|status| &status.loaded),
            Some(Loaded::Ready(3.0))
        ));
    }

    #[test]
    fn global_actions_queue_host_work_and_stage_song_saves() {
        let mut session = Session::default();
        assert!(session.update(Action::Open).is_none());
        assert_eq!(session.take_requests(), [Request::Open]);
        assert!(session.update(Action::Save).is_none());
        session.install(OpenSong::new(Song::new(demo::song(), &[]), None, None));
        assert!(session.update(Action::SaveAs).is_none());
        assert!(matches!(
            session.take_requests().as_slice(),
            [Request::SaveAs { .. }]
        ));
    }

    #[test]
    fn settings_actions_change_only_the_requested_choice() {
        let mut session = Session::default();
        let original = session.settings().metronome;
        assert!(session.update(Action::ToggleMetronome).is_none());
        assert_eq!(session.settings().metronome, !original);
        assert!(session.update(Action::ChooseAudio).is_none());
        assert_eq!(session.take_requests(), [Request::ChooseAudio]);
    }

    #[test]
    fn a_lane_width_is_kept_within_its_bounds_and_none_lets_the_lanes_fill_again() {
        let mut session = Session::default();
        assert_eq!(session.settings().lane_width, None);
        session.update(Action::SetLaneWidth(Some(LaneWidth::from(1000_u32))));
        assert_eq!(session.settings().lane_width.map(LaneWidth::get), Some(320));
        session.update(Action::SetLaneWidth(None));
        assert_eq!(session.settings().lane_width, None);
    }

    #[test]
    fn the_frequencies_toggle_shows_the_strip_it_draws_in_and_leaves_it_shown() {
        let mut session = Session::default();
        let mut hidden = session.settings().clone();
        (hidden.waveform, hidden.frequencies) = (false, false);
        session.update(Action::ReplaceSettings(Box::new(hidden)));
        session.update(Action::ToggleFrequencies);
        let shown = session.settings();
        assert!(shown.waveform && shown.frequencies);
        session.update(Action::ToggleFrequencies);
        let back = session.settings();
        assert!(back.waveform && !back.frequencies);
    }

    #[test]
    fn first_missing_ffmpeg_answer_offers_help_only_once() {
        let mut session = Session::default();
        assert!(matches!(
            session.answer(Answer::FfmpegFound { binary: None }),
            Some(Outcome::FfmpegFound {
                binary: None,
                offer: true
            })
        ));
        assert!(session.settings().ffmpeg_offered);
        assert!(matches!(
            session.answer(Answer::FfmpegFound { binary: None }),
            Some(Outcome::FfmpegFound {
                binary: None,
                offer: false
            })
        ));
        assert!(session.settings().ffmpeg_offered);
    }

    #[test]
    fn settings_form_commits_changes_to_the_session() {
        let mut session = Session::default();
        let mut edited = session.settings().clone();
        edited.auto_jump = !edited.auto_jump;
        session.update(Action::ReplaceSettings(Box::new(edited.clone())));
        assert_eq!(session.settings(), &edited);
    }

    #[test]
    fn generation_changes_when_a_song_is_installed_not_edited() {
        let mut session = Session::default();
        assert_eq!(session.generation(), 0);
        session.install(OpenSong::new(Song::new(demo::song(), &[]), None, None));
        assert_eq!(session.generation(), 1);
        session.song_mut().unwrap().mark_unsaved();
        assert_eq!(session.generation(), 1);
        session.install(OpenSong::new(Song::new(demo::song(), &[]), None, None));
        assert_eq!(session.generation(), 2);
    }

    #[test]
    fn installing_another_song_drops_timing_review_from_its_predecessor() {
        let mut session = Session::default();
        let file = PathBuf::from("first.ogg");
        session.install(OpenSong::new(
            Song::new(demo::song(), &[]),
            None,
            Some(file.clone()),
        ));
        let resolution = charter_document::TicksPerBeat::default();
        let ticket = session.mint_ticket();
        assert!(
            session
                .timing
                .begin(ticket, file.clone(), resolution, Tracker::BeatThis)
        );
        let found = demo::song().timing.clone();
        session.timing.report(
            ticket,
            TimingJob::Found(Ok(found)),
            Some((&file, resolution)),
            true,
        );
        assert_eq!(session.search().phase(), Finding::Review);
        session.install(OpenSong::new(Song::new(demo::song(), &[]), None, None));
        assert_eq!(session.search().phase(), Finding::Idle);
    }

    #[test]
    fn taking_requests_drains_in_order_and_accepts_more() {
        let mut session = Session::default();
        session.request(Request::Open);
        session.request(Request::Pause);
        assert_eq!(session.take_requests(), vec![Request::Open, Request::Pause]);
        assert!(session.take_requests().is_empty());
        session.request(Request::DropAutosave);
        assert_eq!(session.take_requests(), vec![Request::DropAutosave]);
    }

    #[test]
    fn queued_questions_keep_file_and_timing_decisions_in_priority_order() {
        let mut session = Session::default();
        session.files.start_draft();
        let ticket = session.mint_ticket();
        session.timing.begin(
            ticket,
            PathBuf::from("song.ogg"),
            charter_document::TicksPerBeat::default(),
            Tracker::BeatThis,
        );
        session.timing.report(
            ticket,
            TimingJob::DownloadNeeded(crate::TimingAssets::Weights),
            None,
            false,
        );
        assert!(matches!(session.question(), Some(Question::NewSong)));
        session.files.before_replace(true, crate::Discard::Close);
        assert!(matches!(session.question(), Some(Question::SaveChanges)));
        session
            .files
            .answer_save_changes(charter_editor::file_flow::SaveDecision::Cancel);
        session.files.cancel_draft();
        assert!(matches!(
            session.question(),
            Some(Question::DownloadWeights)
        ));
    }

    #[test]
    fn cancelling_draft_discards_its_tags_without_losing_a_queued_save_question() {
        let mut session = Session::default();
        session.update(Action::NewSong);
        session.files.offer_tags(crate::Offer {
            target: crate::TagTarget::Draft,
            title: Some("Other title".to_owned()),
            artist: None,
        });
        session.files.before_replace(true, crate::Discard::Close);
        session.update(Action::CancelNewSong);
        assert!(matches!(session.question(), Some(Question::SaveChanges)));
        assert_eq!(session.questions().count(), 1);
    }

    #[test]
    fn recovery_pauses_while_leaving_or_restoring_a_song() {
        let mut session = Session::default();
        session.install(OpenSong::new(Song::new(demo::song(), &[]), None, None));
        assert!(session.recovery().is_some());
        session.files.close_sent();
        assert!(session.recovery().is_none());
        let mut restoring_session = Session::default();
        restoring_session.install(OpenSong::new(Song::new(demo::song(), &[]), None, None));
        restoring_session.files.offer_restore(crate::Restoring {
            path: Some(PathBuf::from("song.json")),
            audio: None,
            song: Box::new(Song::new(demo::song(), &[])),
            artwork: None,
        });
        assert!(restoring_session.recovery().is_none());
    }

    #[test]
    fn demo_action_without_a_plugin_does_not_install_a_game_specific_song() {
        let mut session = Session::new(&[]);
        session.answer(Answer::OpenedDemo);
        assert!(session.song().is_none());
        assert!(session.message().is_some());
    }

    #[test]
    fn recovery_plan_only_offers_new_dirty_revisions_after_the_delay() {
        let mut session = Session::default();
        session.install(OpenSong::new(Song::new(demo::song(), &[]), None, None));
        session.song_mut().unwrap().mark_unsaved();
        assert!(session.recovery_plan(10.0).is_some());
        let plan = session.recovery_plan(10.0).unwrap();
        assert!(plan.dirty);
        assert_eq!(plan.autosave, DeadlineAction::Wait(30.0));
        assert_eq!(
            session.recovery_plan(40.0).unwrap().autosave,
            DeadlineAction::Write
        );
    }
}
