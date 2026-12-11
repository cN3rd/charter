#![expect(
    clippy::mod_module_files,
    reason = "the module and its per-concern files share one directory"
)]
//! State shared between the window and its native host.

use crate::{
    Action, Answer, AudioJob, EmbeddedArtwork, FfmpegJob, Files, Leaving, Playback, Request,
    Settings, Ticket, TimingJob,
};
use charter_audio::playback::{Analysis, AudioStatus, Loaded, OfFile};
use charter_core::RulesetPlugin;
use charter_core::{LaneIndex, Tick};
use charter_editor::file_flow::SaveLocation;
use charter_editor::timing_search::{SearchResult, TimingSearch};
use charter_editor::{DeadlineAction, OpenSong};

/// View-only work produced by a model update or host answer.
#[derive(Debug, Default)]
pub enum Outcome {
    /// No view reaction is needed.
    #[default]
    None,
    /// Ask the platform clipboard for text before completing a paste.
    PasteRequested,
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
    /// Reset the installation UI after an unsuccessful download.
    FfmpegFailed,
    /// Reset the installation UI after a successful download.
    FfmpegInstalled,
    /// Show download progress.
    FfmpegProgress(f32),
    /// A layer name edit has finished and its draft needs attention.
    LayerRenamed,
    /// The chart changed and lane key state must be cleared.
    ChartOpened,
    /// A timing-window edit may need a view response.
    TimingEdited(Option<charter_editor::Refusal>),
}

impl Outcome {
    /// Whether an update needs no view reaction.
    #[must_use]
    pub const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    /// Whether an update needs a view reaction.
    #[must_use]
    pub const fn is_some(&self) -> bool {
        !self.is_none()
    }
}

mod artwork;
mod clipboard;
mod edit;
mod files;
mod formats;
mod playback;
mod timing;

/// Actions that alter a note or held lane key rather than a panel.
const fn is_key_action(action: &Action) -> bool {
    matches!(
        action,
        Action::Move(_)
            | Action::MoveMeasure(_)
            | Action::FinerSnap
            | Action::CoarserSnap
            | Action::Toggle(..)
            | Action::LaneUp(_)
            | Action::LanesReleased
            | Action::Undo
            | Action::Redo
            | Action::Place { .. }
            | Action::Stretch { .. }
    )
}

/// JSON representation of selected notes on the system clipboard.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct Clipped {
    /// Notes stored under a key distinct from ordinary clipboard text.
    pub charter_notes: Vec<charter_core::Object>,
}

/// Copied notes and text waiting to be sent to the host clipboard.
#[derive(Debug, Default)]
pub struct Clipboard {
    /// The notes copied last, their ticks counted from the earliest's.
    pub clip: Vec<charter_core::Object>,
    /// Text to put on the system clipboard this frame.
    pub out: Option<String>,
}

/// The open song and its pending save request.
#[derive(Debug)]
pub struct Opened {
    /// The song, its file and its recovery bookkeeping.
    pub editing: OpenSong,
    /// Last save requested since host work was drained.
    pub saving: Option<SaveLocation>,
    /// In-progress lane-key chord and hold placement.
    pub typing: Typing,
    /// Destination of a paste waiting for the platform clipboard.
    pub paste_at: Option<Tick>,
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

/// Editing state carried across lane-key actions and playhead answers.
#[derive(Debug, Default)]
pub struct Typing {
    /// Whether the current chord placed a note.
    pub placed: bool,
    /// Held taps, by lane and start tick.
    pub holding: Vec<(LaneIndex, Tick)>,
    /// The audio position when each held tap was pressed.
    pub pressed: Vec<(LaneIndex, f64)>,
    /// History step before the first note in the chord.
    pub chord_since: Option<usize>,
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
    /// Results of this search alone may affect the session.
    timing_ticket: Option<Ticket>,
    /// Results of this audio load alone may affect the session.
    audio_ticket: Option<Ticket>,
    /// Results of this installation alone may affect the session.
    ffmpeg_ticket: Option<Ticket>,
    /// Only this export's completion may affect the session.
    export_ticket: Option<Ticket>,
    /// Audio file the host was last asked to load.
    wanted_audio: Option<std::path::PathBuf>,
    /// The message shown to the user after an error or refused edit.
    failure: Option<String>,
    /// Choices kept by the host between runs.
    settings: Settings,
    /// Pending file operations and their decisions.
    files: Files,
    /// Playback and audio host status.
    playback: Playback,
    /// Waveform and onset analysis results.
    analysis: Analysis,
    /// Automatic timing search state.
    search: TimingSearch,
    /// Artwork decoded before its song was opened.
    pending_embedded: Option<EmbeddedArtwork>,
    /// Decoded artwork and the previews parked alongside undo history.
    artwork: artwork::ArtworkState,
    /// Notes and outgoing text for the platform clipboard.
    clipboard: Clipboard,
    /// Refusal to show beside the timing view's rejected edit.
    timing_refusal: Option<charter_editor::Refusal>,
    /// The timing window's grid, which a gridded metronome follows; beats until it is set.
    timing_grid: Option<charter_core::NoteValue>,
    /// Whether files dropped on the window never arrive, so messages offer choosing instead.
    no_drops: bool,
}

impl Session {
    /// Apply persisted choices independently of the open song.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "only persisted preferences are dispatched to this helper"
    )]
    fn update_preferences(&mut self, action: &Action) -> bool {
        match action {
            Action::ToggleLayerColours => {
                self.settings.colour_notes_by_layer = !self.settings.colour_notes_by_layer;
            }
            Action::ClearRecent => self.settings.recent.clear(),
            Action::ToggleSongPanel => self.settings.song_panel = !self.settings.song_panel,
            Action::ToggleMetronome => self.settings.metronome = !self.settings.metronome,
            Action::ToggleTicks => self.settings.note_ticks = !self.settings.note_ticks,
            Action::ToggleTunedLanes => self.settings.tuned_lanes = !self.settings.tuned_lanes,
            Action::SetGrid(grid) => self.settings.grid = *grid,
            Action::SetVolumes(volumes) => self.settings.volumes = *volumes,
            _ => return false,
        }
        true
    }

    /// Apply an action, returning only view work it caused.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "view-only actions, such as showing help, leave the model unchanged"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "one dispatch arm per action family keeps the protocol readable in one place"
    )]
    pub fn update(&mut self, action: Action) -> Outcome {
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
        if is_key_action(&action) {
            self.update_keys(action);
            return Outcome::None;
        }
        if self.update_preferences(&action) {
            return Outcome::None;
        }
        match action {
            Action::OpenDemo => self.open_demo(),
            Action::NewSong => self.files.new_song = true,
            Action::CancelNewSong => {
                self.files.new_song = false;
                self.files.draft_audio = None;
                self.pending_embedded = None;
            }
            Action::CreateSong { ruleset, song } => self.create_song(&ruleset, &song),
            Action::AnswerSaveChanges(choice) => self.answer_save_changes(choice),
            Action::AnswerRestore(restore) => self.answer_restore(restore),
            Action::ReviewDraftTags { blank, differs } => self.review_draft_tags(blank, differs),
            Action::AcceptTags => self.accept_tags(),
            Action::DismissTags => self.files.offer = None,
            Action::ImportSong => self.ask_import(),
            Action::ExportSong => self.ask_export(),
            Action::ChooseFormat(choice) => self.choose_format(choice),
            Action::CancelFormat => self.files.choosing = None,
            Action::Open => self.request(Request::Open),
            Action::OpenRecent(path) => self.request(Request::OpenPath { path }),
            Action::Save => {
                if let Some(open) = self.open.as_mut() {
                    open.saving = Some(SaveLocation::InPlace);
                }
            }
            Action::SaveAs => {
                if let Some(open) = self.open.as_mut() {
                    open.saving = Some(SaveLocation::Elsewhere);
                }
            }
            Action::ChooseTimingFile => self.request(Request::ChooseTimingFile),
            Action::CancelTiming => {
                self.search.cancel();
                self.timing_ticket = None;
            }
            Action::ChooseAudio => self.request(Request::ChooseAudio),
            Action::ChooseArtwork => self.request(Request::ChooseArtwork),
            Action::ChooseSnapshotFolder => self.request(Request::ChooseSnapshotFolder),
            Action::ChooseFfmpeg => self.request(Request::ChooseFfmpeg),
            Action::Preview(clicks) => self.request(Request::Preview {
                clicks,
                volumes: self.settings.volumes,
            }),
            Action::Fail(why) => self.failure = Some(why),
            Action::DismissFailure => self.failure = None,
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
                if self.ffmpeg_ticket.is_none() {
                    let ticket = self.mint_ticket();
                    self.ffmpeg_ticket = Some(ticket);
                    self.request(Request::InstallFfmpeg { ticket });
                }
            }
            Action::ReplaceSettings(settings) => {
                if self.settings.ffmpeg_path != settings.ffmpeg_path {
                    self.ffmpeg_ticket = None;
                }
                self.settings = *settings;
            }
            Action::CloseRequested => self.close_requested(),
            Action::CloseSent => self.files.leaving = Leaving::Going,
            Action::CheckAudio => self.forget_stale_audio(),
            Action::Here(tick, action) => {
                if let Some(was) = self.song().map(charter_editor::Song::cursor) {
                    self.update(Action::JumpTo(tick));
                    self.update(*action);
                    self.update(Action::JumpTo(was));
                }
            }
            Action::PasteHere(tick) => {
                if let Some(open) = self.open.as_mut() {
                    open.paste_at = Some(tick);
                    return Outcome::PasteRequested;
                }
            }
            transport @ (Action::TogglePlay
            | Action::Audition(_)
            | Action::PlaySnippet(_)
            | Action::Loop { .. }) => self.update_transport(&transport),
            playback @ (Action::MuteMetronome(_)
            | Action::NudgeRate(_)
            | Action::SetRate(_)
            | Action::ToggleRate) => {
                if self.update_playback(playback).is_some() {
                    self.replay();
                }
            }
            clipboard @ (Action::DeleteSelection
            | Action::Copy
            | Action::Cut
            | Action::Paste(_)
            | Action::Duplicate
            | Action::ShiftSelection { .. }
            | Action::Mirror
            | Action::Quantize
            | Action::ChangeNotes(_)
            | Action::Pattern { .. }
            | Action::ResizeNotes(_)
            | Action::MoveSelection { .. }) => self.update_clipboard(&clipboard),
            layer_action @ (Action::AddLayer
            | Action::SetActiveLayer(_)
            | Action::StepLayer(_)
            | Action::MoveSelectionToLayer(_)
            | Action::SelectLayer(_)
            | Action::SetLayerView(..)
            | Action::SoloLayer(_)
            | Action::SetLayerLocked(..)
            | Action::RecolourLayer(..)
            | Action::RenameLayer(..)
            | Action::MoveLayer { .. }
            | Action::MergeActiveLayer
            | Action::MergeLayer(_)
            | Action::DeleteLayer(..)
            | Action::CopyLayerToChart { .. }
            | Action::ToggleActiveLayerView
            | Action::OpenChart(_)) => {
                return match self.update_layer(layer_action) {
                    Some(Action::RenameLayer(..)) => Outcome::LayerRenamed,
                    Some(Action::OpenChart(_)) => Outcome::ChartOpened,
                    _ => Outcome::None,
                };
            }
            navigation @ (Action::JumpTo(_)
            | Action::JumpEnd
            | Action::JumpSection(_)
            | Action::Select(..)
            | Action::SelectBetween { .. }
            | Action::ClearSelection
            | Action::SelectAll
            | Action::SelectLane(_)) => self.update_navigation(&navigation),
            timing @ (Action::SetBpmAt(..)
            | Action::MovePointTo(..)
            | Action::SetMetadata(_)
            | Action::SetSetting { .. }
            | Action::SetMeterAt(..)
            | Action::RemoveTimingAt(_)
            | Action::SetOffset(_)
            | Action::AddBpm
            | Action::NudgeOffset(_)
            | Action::ImportTiming(_)
            | Action::ResetTiming
            | Action::MoveTiming { .. }
            | Action::Timing(_)
            | Action::MoveMarker { .. }
            | Action::ToggleBookmark
            | Action::NudgeBpm(_)
            | Action::SetSection(_)
            | Action::RemoveMarker(_)
            | Action::FindTiming(_)) => {
                return if matches!(self.update_timing(timing), Some(Action::Timing(_))) {
                    let refusal = self.timing_refusal.take();
                    if refusal.is_none()
                        && matches!(
                            self.playback.playing,
                            Some(charter_editor::playback::Mode::Loop(..))
                        )
                    {
                        self.replay();
                    }
                    Outcome::TimingEdited(refusal)
                } else {
                    Outcome::None
                };
            }
            _ => {}
        }
        Outcome::None
    }

    /// Apply a host answer, returning only view work it caused.
    #[expect(
        clippy::too_many_lines,
        reason = "one arm per host answer keeps the protocol exhaustive in one place"
    )]
    pub fn answer(&mut self, answer: Answer) -> Outcome {
        match answer {
            Answer::Timing { ticket, result } => {
                if self.timing_ticket != Some(ticket) {
                    return Outcome::None;
                }
                if matches!(result, TimingJob::Found(..)) {
                    self.timing_ticket = None;
                }
                return self.answer_timing(result);
            }
            Answer::Audio { ticket, result } => {
                if self.audio_ticket != Some(ticket) {
                    return Outcome::None;
                }
                return self.answer_audio(result);
            }
            Answer::Ffmpeg { ticket, result } => {
                if self.ffmpeg_ticket != Some(ticket) {
                    return Outcome::None;
                }
                if matches!(
                    result,
                    FfmpegJob::Failed { .. } | FfmpegJob::Installed { .. }
                ) {
                    self.ffmpeg_ticket = None;
                }
                return self.answer_ffmpeg(result);
            }
            Answer::Opened { path, bytes } => self.open_bytes(&path, &bytes),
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
                self.failure = Some(format!("{} cannot play: {why}", file.display()));
                self.playback.audio = Some(AudioStatus {
                    file,
                    loaded: Loaded::Failed,
                });
            }
            Answer::AudioNotCopied { why } => {
                self.failure = Some(format!("Audio not copied: {why}"));
            }
            Answer::PlaybackEnded => self.playback.playing = None,
            Answer::UsedFfmpegPath { path } => self.use_ffmpeg_path(&path),
            Answer::Saved(result) => self.saved(&result),
            playhead @ Answer::Playhead(_) => {
                self.answer_playhead(playhead);
            }
            Answer::TimingFileFailed { why } => {
                self.failure = Some(format!("Could not read the timing: {why}"));
            }
            Answer::Failed { why } => self.failure = Some(why),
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
            Answer::TimingFileRead { text } => return Outcome::TimingFileRead(text),
            Answer::FfmpegFound { binary } => {
                let offer = binary.is_none() && self.offer_ffmpeg_if_new();
                return Outcome::FfmpegFound { binary, offer };
            }
        }
        Outcome::None
    }

    /// Apply a current timing worker's progress or result.
    fn answer_timing(&mut self, result: TimingJob) -> Outcome {
        match result {
            TimingJob::Found(found) => {
                let open = self.open.as_ref().and_then(|open| {
                    open.editing
                        .audio_file()
                        .map(|file| (file, open.editing.song.document().document().ticks_per_beat))
                });
                match self.search.finish(
                    found,
                    open.as_ref()
                        .map(|(file, resolution)| (file.as_path(), *resolution)),
                    self.open.is_some(),
                ) {
                    SearchResult::Ignored => {}
                    SearchResult::Mismatch => {
                        self.failure = Some(
                            "The timing found no longer fits the open song, so it was not used"
                                .into(),
                        );
                    }
                    SearchResult::Review => self.failure = None,
                    SearchResult::Failed(why) => {
                        self.failure = Some(format!("No timing found: {why}"));
                    }
                }
            }
            TimingJob::Refused { why } => {
                self.failure = Some(format!("Finding the timing was refused: {why}"));
            }
            TimingJob::FindingProgress(share) => self.search.progress(share),
            TimingJob::WeightsNeeded => self.search.weights_needed(),
            TimingJob::WeightsProgress(share) => self.search.weights_progress(share),
            TimingJob::GpuMissing => self.search.gpu_missing(),
        }
        Outcome::None
    }

    /// Apply a current decoder's audio and analysis.
    fn answer_audio(&mut self, result: AudioJob) -> Outcome {
        match result {
            AudioJob::Ready { file, seconds } => {
                self.playback.audio = Some(AudioStatus {
                    file,
                    loaded: Loaded::Ready(seconds),
                });
            }
            AudioJob::Failed { file, why } => {
                self.failure = Some(format!("{} cannot play: {why}", file.display()));
                self.playback.audio = Some(AudioStatus {
                    file,
                    loaded: Loaded::Failed,
                });
            }
            AudioJob::WaveformReady { file, peaks } => {
                self.analysis.waveform = Some(OfFile { file, value: peaks });
            }
            AudioJob::SpectrumReady { file, spectrum } => {
                return Outcome::SpectrumReady { file, spectrum };
            }
            AudioJob::OnsetsReady { file, onsets } => {
                self.analysis.onsets = Some(OfFile {
                    file,
                    value: onsets,
                });
            }
        }
        Outcome::None
    }

    /// Apply progress or a result from the current `FFmpeg` installation.
    fn answer_ffmpeg(&mut self, result: FfmpegJob) -> Outcome {
        match result {
            FfmpegJob::Failed { why } => {
                self.failure = Some(format!("ffmpeg did not install: {why}"));
                Outcome::FfmpegFailed
            }
            FfmpegJob::Installed { path } => {
                self.use_ffmpeg_path(&path);
                Outcome::FfmpegInstalled
            }
            FfmpegJob::Progress(share) => Outcome::FfmpegProgress(share),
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
        if self.files.leaving != Leaving::Staying || self.files.restoring.is_some() {
            return None;
        }
        Some((&self.open.as_ref()?.editing, &self.settings))
    }

    /// Plan the next recovery write without giving the host mutable access to the song.
    pub fn recovery_plan(&mut self, now: f64) -> Option<RecoveryPlan<'_>> {
        if self.files.leaving != Leaving::Staying || self.files.restoring.is_some() {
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
        self.export_ticket = None;
        self.timing_ticket = None;
        self.audio_ticket = None;
        self.wanted_audio = None;
        self.open = Some(Opened {
            editing,
            saving: None,
            typing: Typing::default(),
            paste_at: None,
        });
        self.generation = self.generation.wrapping_add(1);
        self.artwork = artwork::ArtworkState::default();
    }

    /// Reserve a distinct identity even when a new song uses the same audio path.
    pub(crate) const fn mint_ticket(&mut self) -> Ticket {
        self.next_ticket = self.next_ticket.wrapping_add(1);
        Ticket(self.next_ticket)
    }

    /// The search the host may still report.
    #[must_use]
    pub const fn timing_ticket(&self) -> Option<Ticket> {
        self.timing_ticket
    }

    /// The audio load the host may still report.
    #[must_use]
    pub const fn audio_ticket(&self) -> Option<Ticket> {
        self.audio_ticket
    }

    /// The installation the host may still report.
    #[must_use]
    pub const fn ffmpeg_ticket(&self) -> Option<Ticket> {
        self.ffmpeg_ticket
    }

    /// The export the host may still report.
    #[must_use]
    pub const fn export_ticket(&self) -> Option<Ticket> {
        self.export_ticket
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
    pub const fn timing_grid(&self) -> Option<charter_core::NoteValue> {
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
        self.ffmpeg_ticket = None;
        self.settings.ffmpeg_path = path.to_string_lossy().into_owned();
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
    pub const fn take_prefill(&mut self) -> Option<crate::Offer> {
        self.files.prefill.take()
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
        &self.search
    }

    /// Copied notes and outgoing clipboard text.
    #[must_use]
    pub const fn clipboard(&self) -> &Clipboard {
        &self.clipboard
    }

    /// The current user-facing message.
    #[must_use]
    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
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
        self.files.data_folder = folder;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use charter_audio::playback::Loaded;
    use charter_editor::Song;
    use charter_editor::timing_search::{Finding, Tracker};
    use charter_stepmania::demo;
    use std::path::PathBuf;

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
    fn a_failure_shows_until_dismissed() {
        let mut session = Session::default();
        assert!(session.update(Action::Fail("no".into())).is_none());
        assert_eq!(session.failure(), Some("no"));
        assert!(session.update(Action::DismissFailure).is_none());
        assert_eq!(session.failure(), None);
    }

    #[test]
    fn audio_answers_update_load_state_and_report_failure() {
        let mut session = Session::default();
        let ticket = session.mint_ticket();
        session.audio_ticket = Some(ticket);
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
        assert_eq!(session.failure(), Some("song.ogg cannot play: bad audio"));
    }

    #[test]
    fn playback_end_answer_stops_playback_without_host_request() {
        let mut session = Session::default();
        session.playback.playing = Some(charter_editor::playback::Mode::Cursor);
        assert!(session.answer(Answer::PlaybackEnded).is_none());
        assert!(session.playback.playing.is_none());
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
        assert_eq!(session.failure(), None);
        assert_eq!(session.search.phase(), Finding::Idle);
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
        assert_eq!(session.failure(), Some("No timing found: no beats"));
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
        assert_eq!(session.search.phase(), Finding::Running(None));
        assert_eq!(session.failure(), None);
        session.answer(Answer::Timing {
            ticket: *current,
            result: TimingJob::Found(Err("current".into())),
        });
        assert_eq!(session.failure(), Some("No timing found: current"));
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
            session.opened().unwrap().saving,
            Some(SaveLocation::Elsewhere)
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
    fn first_missing_ffmpeg_answer_offers_help_only_once() {
        let mut session = Session::default();
        assert!(matches!(
            session.answer(Answer::FfmpegFound { binary: None }),
            Outcome::FfmpegFound {
                binary: None,
                offer: true
            }
        ));
        assert!(session.settings().ffmpeg_offered);
        assert!(matches!(
            session.answer(Answer::FfmpegFound { binary: None }),
            Outcome::FfmpegFound {
                binary: None,
                offer: false
            }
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
    fn recovery_pauses_while_leaving_or_restoring_a_song() {
        let mut session = Session::default();
        session.install(OpenSong::new(Song::new(demo::song(), &[]), None, None));
        assert!(session.recovery().is_some());
        session.files.leaving = Leaving::Going;
        assert!(session.recovery().is_none());
        session.files.leaving = Leaving::Staying;
        session.files.restoring = Some(crate::Restoring {
            path: Some(PathBuf::from("song.json")),
            audio: None,
            song: Box::new(Song::new(demo::song(), &[])),
            artwork: None,
        });
        assert!(session.recovery().is_none());
    }

    #[test]
    fn demo_action_without_a_plugin_does_not_install_a_game_specific_song() {
        let mut session = Session::new(&[]);
        session.answer(Answer::OpenedDemo);
        assert!(session.song().is_none());
        assert!(session.failure().is_some());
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
