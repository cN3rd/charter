//! The native host for the editor window: file dialogs, disk I/O, playback and timing search.

use std::path::{Path, PathBuf};

use charter_document::FileName;
use charter_plugin::SongResource;
use charter_session::{Action, Answer, Request, Saved, Session, Ticket};
use charter_ui::Window;

use crate::audio_preparation::AudioPreparation;
use crate::disk::Disk;
use crate::ffmpeg::{self, Ffmpeg};
use crate::finder::Finder;
use crate::player::Player;
use crate::recovery::Recovery;
use crate::report::chain;
use crate::{SETTINGS, disk, picture, project_file, song_dialog};

/// The editor window, and the files and dialogs it asks for.
pub(crate) struct Host<D: Disk> {
    /// Headless editor model, owned independently of the view.
    pub(crate) session: Session,
    /// Editor UI that requests file and audio operations from this host.
    pub(crate) window: Window,
    /// Native services, independent of the view.
    pub(crate) service: Service<D>,
}

/// Native file, audio and timing services.
pub(crate) struct Service<D: Disk> {
    /// Where the autosave is kept, when the user's data folder is known.
    pub(crate) recovery: Recovery,
    /// Audio playback for the open song.
    pub(crate) player: Player,
    /// The current decoding and analysis activity.
    pub(crate) audio: AudioPreparation,
    /// One tagged native clipboard read for a menu paste.
    pub(crate) clipboard: ClipboardActivity,
    /// Finds timing from the audio, and downloads the beat tracker it needs.
    pub(crate) finder: Finder,
    /// `FFmpeg` checked for the settings page and audio export.
    pub(crate) ffmpeg: Ffmpeg,
    /// File operations, replaceable with in-memory storage in tests.
    pub(crate) disk: D,
    /// One owned export job; saves still run synchronously to preserve their revision ordering.
    pub(crate) export: ExportActivity,
}

/// Export result with the path and reason if an output failed.
type ExportResult = Result<(), (PathBuf, String)>;

/// One pending native clipboard read for a menu paste and the window backing its display.
#[derive(Default)]
pub(crate) struct ClipboardActivity {
    /// Root window whose display connection remains alive while a worker reads.
    window: Option<std::sync::Arc<egui_winit::winit::window::Window>>,
    /// Native read in progress, if any.
    phase: ClipboardPhase,
}

/// Whether one tagged native clipboard read is still pending.
#[derive(Default)]
enum ClipboardPhase {
    /// There is no clipboard read pending.
    #[default]
    Idle,
    /// A worker is reading clipboard text for this paste request.
    Reading {
        /// Identity of the session's paste target.
        ticket: Ticket,
        /// Native clipboard result, or none if it was unavailable.
        receive: std::sync::mpsc::Receiver<Option<String>>,
    },
    /// Old native read is still running; only the latest replacement is wanted.
    Stopping {
        /// Previous worker's result stream, retained until its sender exits.
        receive: std::sync::mpsc::Receiver<Option<String>>,
        /// Most recent replacement, if one is still wanted.
        next: Option<Ticket>,
    },
    /// No native display is available; reply with local-copy fallback on the next poll.
    Unavailable {
        /// Paste request to answer.
        ticket: Ticket,
    },
}

impl ClipboardActivity {
    /// Retain the native display for Wayland clipboard access on the worker.
    pub(crate) const fn new(
        window: Option<std::sync::Arc<egui_winit::winit::window::Window>>,
    ) -> Self {
        Self {
            window,
            phase: ClipboardPhase::Idle,
        }
    }

    /// Coalesce replacement requests while the old native getter is still running.
    fn start(&mut self, ticket: Ticket) {
        let previous = std::mem::take(&mut self.phase);
        match previous {
            ClipboardPhase::Idle | ClipboardPhase::Unavailable { .. } => self.launch(ticket),
            ClipboardPhase::Reading { receive, .. } | ClipboardPhase::Stopping { receive, .. } => {
                self.phase = ClipboardPhase::Stopping {
                    receive,
                    next: Some(ticket),
                };
            }
        }
    }

    /// Begin the native read only when there is a real display and no older worker.
    fn launch(&mut self, ticket: Ticket) {
        let Some(window) = self.window.clone() else {
            self.phase = ClipboardPhase::Unavailable { ticket };
            return;
        };
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            drop(send.send(native_clipboard_text(&window)));
        });
        self.phase = ClipboardPhase::Reading { ticket, receive };
    }

    /// Whether a native read is still pending.
    pub(crate) const fn is_running(&self) -> bool {
        matches!(
            self.phase,
            ClipboardPhase::Reading { .. }
                | ClipboardPhase::Stopping { .. }
                | ClipboardPhase::Unavailable { .. }
        )
    }

    /// Identity of the pending read, if any.
    pub(crate) const fn ticket(&self) -> Option<Ticket> {
        match &self.phase {
            ClipboardPhase::Idle => None,
            ClipboardPhase::Reading { ticket, .. } | ClipboardPhase::Unavailable { ticket } => {
                Some(*ticket)
            }
            ClipboardPhase::Stopping { next, .. } => *next,
        }
    }

    /// Forget the logical request but keep the receiver until its native getter exits.
    pub(crate) fn cancel(&mut self) {
        let previous = std::mem::take(&mut self.phase);
        self.phase = match previous {
            ClipboardPhase::Reading { receive, .. } | ClipboardPhase::Stopping { receive, .. } => {
                ClipboardPhase::Stopping {
                    receive,
                    next: None,
                }
            }
            ClipboardPhase::Idle | ClipboardPhase::Unavailable { .. } => ClipboardPhase::Idle,
        };
    }

    /// Poll the worker for a tagged answer without blocking the window.
    pub(crate) fn poll(&mut self, answers: &mut Vec<Answer>) -> bool {
        let phase = std::mem::take(&mut self.phase);
        match phase {
            ClipboardPhase::Idle => false,
            ClipboardPhase::Unavailable { ticket } => {
                answers.push(Answer::ClipboardRead { ticket, text: None });
                false
            }
            ClipboardPhase::Reading { ticket, receive } => match receive.try_recv() {
                Ok(text) => {
                    answers.push(Answer::ClipboardRead {
                        ticket,
                        text: text.filter(|text| !text.is_empty()),
                    });
                    false
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.phase = ClipboardPhase::Reading { ticket, receive };
                    true
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    answers.push(Answer::ClipboardRead { ticket, text: None });
                    answers.push(Answer::Failed {
                        why: "clipboard worker stopped before reading text".to_owned(),
                    });
                    false
                }
            },
            ClipboardPhase::Stopping { receive, next } => match receive.try_recv() {
                Ok(_) | Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.phase = ClipboardPhase::Stopping { receive, next };
                    true
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if let Some(ticket) = next {
                        self.launch(ticket);
                    }
                    self.is_running()
                }
            },
        }
    }
}

/// Read text on the worker from a live window's display, or permit local-copy fallback.
fn native_clipboard_text(window: &egui_winit::winit::window::Window) -> Option<String> {
    egui_winit_clipboard::text(window)
}

/// Files to publish for a single export, with the main file published last.
struct ExportPlan {
    /// Session generation to answer.
    ticket: Ticket,
    /// Main destination.
    path: PathBuf,
    /// Main exported bytes.
    bytes: Vec<u8>,
    /// Companion files and their bytes.
    beside: Vec<(PathBuf, Vec<u8>)>,
    /// Audio and artwork resources to transfer.
    resources: Vec<(PathBuf, PathBuf, SongResource)>,
}

/// One native export, including its identity and completion receiver.
#[derive(Default)]
pub(crate) enum ExportActivity {
    /// There is no export in progress.
    #[default]
    Idle,
    /// Files are being published by the owned worker.
    Writing {
        /// Identity of the session's export request.
        ticket: Ticket,
        /// Main destination, which is published after all companions.
        path: PathBuf,
        /// One completion or a disconnected worker.
        receive: std::sync::mpsc::Receiver<ExportResult>,
    },
}

impl ExportActivity {
    /// Start an owned export worker when available; otherwise publish synchronously.
    fn start(
        &mut self,
        plan: ExportPlan,
        disk: &impl Disk,
        ffmpeg: Option<&Path>,
        answers: &mut Vec<Answer>,
    ) {
        let ExportPlan {
            ticket,
            path,
            bytes,
            beside,
            resources,
        } = plan;
        if self.is_running() {
            answers.push(Answer::ExportFailed {
                ticket,
                path,
                why: "another export is still running".to_owned(),
            });
            return;
        }
        if let Some(worker) = disk.export_worker() {
            let (send, receive) = std::sync::mpsc::channel();
            let job_path = path.clone();
            let ffmpeg = ffmpeg.map(Path::to_path_buf);
            std::thread::spawn(move || {
                let result = write_export(
                    &*worker,
                    ffmpeg.as_deref(),
                    &path,
                    &bytes,
                    &beside,
                    &resources,
                );
                drop(send.send(result));
            });
            *self = Self::Writing {
                ticket,
                path: job_path,
                receive,
            };
        } else {
            let result = write_export(disk, ffmpeg, &path, &bytes, &beside, &resources);
            finish_export(ticket, path, result, answers);
        }
    }

    /// Whether a worker's export is still pending.
    pub(crate) const fn is_running(&self) -> bool {
        matches!(self, Self::Writing { .. })
    }

    /// Advance the active export and deliver its result, retaining an unfinished worker.
    pub(crate) fn poll(&mut self, answers: &mut Vec<Answer>) -> bool {
        let Self::Writing {
            ticket,
            path,
            receive,
        } = self
        else {
            return false;
        };
        let result = match receive.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return true,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err((
                path.clone(),
                "the export worker stopped before publishing its result; some files may have been replaced".to_owned(),
            )),
        };
        let requested = *ticket;
        let path = path.clone();
        *self = Self::Idle;
        finish_export(requested, path, result, answers);
        false
    }
}

/// The audio files charter plays.
const AUDIO: [&str; 7] = ["ogg", "mp3", "wav", "flac", "aac", "m4a", "mp4"];
/// The pictures a song's artwork can be.
const PICTURES: [&str; 3] = ["png", "jpg", "jpeg"];
/// What can be chosen as a song's artwork: a picture, or audio whose tags hold a cover.
const ARTWORK: [&str; 10] = [
    "png", "jpg", "jpeg", "ogg", "mp3", "wav", "flac", "aac", "m4a", "mp4",
];

#[expect(
    clippy::missing_trait_methods,
    reason = "eframe's defaults for saving, clearing, exiting and input are what charter wants"
)]
impl<D: Disk + 'static> eframe::App for Host<D> {
    #[expect(
        clippy::iter_with_drain,
        reason = "native polling phases reuse the answer buffer and its allocation"
    )]
    fn ui(&mut self, ui: &mut eframe::egui::Ui, _frame: &mut eframe::Frame) {
        self.session.update(Action::CheckAudio);
        self.reconcile_jobs();
        self.handle_requests();
        if self.service.clipboard.is_running() {
            ui.ctx().request_repaint();
        }
        let mut answers = Vec::new();
        if self
            .service
            .audio
            .update(&mut self.service.player, &mut answers)
            | self.service.player.update(&mut answers)
            | self.service.finder.update(&mut answers)
            | self.service.ffmpeg.update(&mut answers)
            | self.service.export.poll(&mut answers)
        {
            ui.ctx().request_repaint();
        }
        self.dispatch_answers(answers.drain(..));
        if self
            .service
            .ffmpeg
            .refresh_async(&self.session, ffmpeg::installed)
            | self.service.finder.refresh_async(&self.session)
        {
            ui.ctx().request_repaint();
        }
        self.dispatch_answers(answers.drain(..));
        self.window.ui(ui, &mut self.session);
        self.reconcile_jobs();
        // Handle manual paste input before a completed menu read, so it can cancel that read.
        if self.service.clipboard.poll(&mut answers) {
            ui.ctx().request_repaint();
        }
        self.dispatch_answers(answers.drain(..));
        if self
            .service
            .ffmpeg
            .refresh_async(&self.session, ffmpeg::installed)
            | self.service.finder.refresh_async(&self.session)
        {
            ui.ctx().request_repaint();
        }
        self.dispatch_answers(answers.drain(..));
        self.handle_requests();
        if self.service.clipboard.is_running() {
            ui.ctx().request_repaint();
        }
        if self.session.recovery().is_some() {
            let now = ui.ctx().input(|input| input.time);
            let stamp_at = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            let wait = self.service.recovery.keep(
                &mut self.session,
                now,
                stamp_at,
                &self.service.disk,
                &mut answers,
            );
            if let Some(seconds) = wait {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(seconds));
            }
            self.dispatch_answers(answers);
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        save_settings(&self.session, storage);
    }
}

/// Persist only the settings differing from their defaults.
pub(crate) fn save_settings(session: &Session, storage: &mut dyn eframe::Storage) {
    storage.set_string(SETTINGS, session.settings().to_kept());
}

impl<D: Disk> Host<D> {
    /// Drop receivers whose jobs are no longer wanted by the session.
    fn reconcile_jobs(&mut self) {
        if self.service.clipboard.ticket().is_some()
            && self.service.clipboard.ticket() != self.session.clipboard_ticket()
        {
            self.service.clipboard.cancel();
        }
        if self.service.audio.ticket().is_some()
            && self.service.audio.ticket() != self.session.audio_ticket()
        {
            self.service.audio.cancel();
        }
        if self.service.finder.ticket().is_some()
            && self.service.finder.ticket() != self.session.timing_ticket()
        {
            self.service.finder.cancel();
        }
        if self.service.ffmpeg.ticket().is_some()
            && self.service.ffmpeg.ticket() != self.session.ffmpeg_ticket()
        {
            self.service.ffmpeg.cancel();
        }
        for tracker in [
            charter_session::Tracker::BeatThis,
            charter_session::Tracker::Mapperatorinator,
        ] {
            if self.service.finder.install_ticket(tracker).is_some()
                && self.service.finder.install_ticket(tracker)
                    != self.session.tracker_install_ticket(tracker)
            {
                self.service.finder.cancel_install(tracker);
            }
        }
    }

    /// Deliver fully formed answers from native services through the model and view.
    pub(crate) fn dispatch_answers(&mut self, answers: impl IntoIterator<Item = Answer>) {
        for answer in answers {
            self.window.answer(&mut self.session, answer);
        }
    }

    /// Serve requests and dispatch their answers until the session has no new requests.
    fn handle_requests(&mut self) {
        loop {
            let requests = self.session.take_requests();
            if requests.is_empty() {
                break;
            }
            for request in requests {
                let mut answers = Vec::new();
                self.service.serve(&self.session, request, &mut answers);
                self.dispatch_answers(answers);
            }
        }
    }
}

impl<D: Disk> Service<D> {
    /// Serve a native request and collect its answers without drawing the view.
    #[expect(
        clippy::too_many_lines,
        reason = "all request variants are dispatched together"
    )]
    pub(crate) fn serve(&mut self, session: &Session, request: Request, answers: &mut Vec<Answer>) {
        match request {
            Request::ReadClipboard { ticket } => self.clipboard.start(ticket),
            Request::SaveAs { name, bytes } => {
                let name = name.strip_suffix(".json").unwrap_or(&name);
                match song_dialog().set_file_name(name).save_file() {
                    Some(path) => self.save_as(session, &path, &bytes, answers),
                    None => answers.push(Answer::Saved(Saved::Cancelled)),
                }
            }
            Request::Open => {
                if let Some(path) = song_dialog().pick_file() {
                    self.read(&path, answers);
                }
            }
            Request::ChooseSnapshotFolder => {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    answers.push(Answer::UsedSnapshotFolder { folder });
                }
            }
            Request::ChooseFfmpeg => {
                if let Some(path) = rfd::FileDialog::new().pick_file() {
                    answers.push(Answer::UsedFfmpegPath { path });
                }
            }
            Request::ChooseTracker { tracker } => {
                if let Some(path) = rfd::FileDialog::new().pick_file() {
                    answers.push(Answer::UsedTrackerPath { tracker, path });
                }
            }
            Request::ChooseTimingFile => {
                let dialog =
                    session
                        .plugins()
                        .iter()
                        .fold(rfd::FileDialog::new(), |dialog, plugin| {
                            if let Some(format) = plugin.timing_format() {
                                dialog.add_filter(format.name, format.extensions)
                            } else {
                                dialog
                            }
                        });
                if let Some(path) = dialog.add_filter("text", &["txt"]).pick_file() {
                    self.read_timing(&path, answers);
                }
            }
            Request::ChooseImport {
                formats,
                companions,
            } => {
                if let Some(path) = filtered(rfd::FileDialog::new(), &formats).pick_file() {
                    self.read_import(&path, &companions, answers);
                }
            }
            Request::ChooseExport { name, formats } => {
                if let Some(path) = filtered(rfd::FileDialog::new(), &formats)
                    .set_file_name(name)
                    .save_file()
                {
                    answers.push(Answer::ExportedSong { path });
                }
            }
            Request::ChooseAudio => {
                if let Some(file) = rfd::FileDialog::new()
                    .add_filter("audio", &AUDIO)
                    .pick_file()
                {
                    answers.push(Answer::UsedAudio { file });
                }
            }
            Request::ChooseArtwork => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("picture or audio with a cover", &ARTWORK)
                    .add_filter("picture", &PICTURES)
                    .add_filter("audio with a cover", &AUDIO)
                    .pick_file()
                {
                    self.choose_artwork(&path, answers);
                }
            }
            Request::FindTiming {
                ticket,
                file,
                ticks_per_beat,
                tracker,
            } => {
                if self.finder.ticket() != Some(ticket) {
                    self.finder.cancel();
                }
                let audio_file = session.audio_file();
                let onsets = session
                    .analysis()
                    .onsets(audio_file.as_deref())
                    .map(<[_]>::to_vec);
                let decoded = self
                    .audio
                    .decoded_for(&self.player, &file, session.audio_ticket());
                self.finder.find(
                    ticket,
                    file,
                    decoded,
                    ticks_per_beat,
                    onsets,
                    tracker,
                    session.settings().tracker_path(tracker).to_owned(),
                    answers,
                );
            }
            Request::DownloadWeights { ticket } => self.finder.download(ticket, answers),
            Request::InstallFfmpeg { ticket } => {
                self.ffmpeg
                    .start(ticket, crate::binary::native_platform(), answers);
            }
            Request::InstallTracker { ticket, tracker } => {
                self.finder.install_tracker(
                    ticket,
                    tracker,
                    crate::binary::native_platform(),
                    answers,
                );
            }
            Request::FindTimingOnCpu { ticket } => self.finder.find_on_cpu(ticket, answers),
            Request::LoadAudio { ticket, file } => {
                self.player.clear(answers);
                let project = session.opened().and_then(|open| open.editing.song_folder());
                self.audio.start(ticket, file, project.as_deref());
            }
            playback @ (Request::Play { .. }
            | Request::Preview { .. }
            | Request::Volume(_)
            | Request::Pause
            | Request::Seek(_)
            | Request::Rate(_)) => self.player.serve(&playback, answers),
            Request::Write { path, bytes } => self.write(session, path, &bytes, answers),
            Request::WriteExport {
                ticket,
                path,
                bytes,
                beside,
                resources,
            } => self.export.start(
                ExportPlan {
                    ticket,
                    path,
                    bytes,
                    beside,
                    resources,
                },
                &self.disk,
                self.ffmpeg.binary(),
                answers,
            ),
            Request::CopyAudio { from, to } => {
                let transfer = disk::Transfer {
                    from: &from,
                    to: &to,
                };
                if let Err(error) = disk::copy_whole(&self.disk, transfer) {
                    let why = format!("{} to {}: {}", from.display(), to.display(), chain(&error));
                    answers.push(Answer::AudioNotCopied { why });
                }
            }
            Request::ReadTags { file } => {
                // A file that cannot be read has no tags, which leaves the song as it is.
                if let Ok(bytes) = self.disk.read(&file) {
                    let extension = file.extension().and_then(|extension| extension.to_str());
                    let tags = charter_audio::tags(bytes, extension);
                    answers.push(Answer::TagsRead {
                        file: file.clone(),
                        title: tags.title,
                        artist: tags.artist,
                    });
                    if let Some(artwork) = tags.artwork
                        && let Some(found) = picture(artwork.bytes)
                    {
                        answers.push(Answer::ArtworkEmbedded {
                            file: file.clone(),
                            extension: artwork.extension.to_owned(),
                            picture: found,
                        });
                    }
                }
            }
            Request::DecodeArtwork { bytes } => {
                let found = picture(bytes);
                answers.push(Answer::ArtworkRestored { picture: found });
            }
            Request::ReadArtwork { file } => {
                let found = self.disk.read(&file).ok().and_then(picture);
                answers.push(Answer::ArtworkRead {
                    file,
                    picture: found,
                });
            }
            Request::OpenPath { path } => self.read(&path, answers),
            Request::LookAtSong { path } => {
                let bytes = self.disk.read(&path).map_err(|error| error.to_string());
                answers.push(Answer::Looked { path, bytes });
            }
            Request::DropAutosave => {
                if let Err(why) = self.recovery.drop(&self.disk) {
                    answers.push(Answer::Failed { why });
                }
            }
        }
    }

    /// Read the song at `path`, or report the read failure.
    pub(crate) fn read(&self, path: &Path, answers: &mut Vec<Answer>) {
        match self.disk.read(path) {
            Ok(bytes) => answers.push(Answer::Opened {
                path: path.to_path_buf(),
                bytes,
            }),
            Err(error) => answers.push(Answer::Refused {
                path: path.to_path_buf(),
                why: error.to_string(),
                not_found: error.kind() == std::io::ErrorKind::NotFound,
            }),
        }
    }

    /// Writes the song and its accompanying assets, reporting the outcome to the window.
    pub(crate) fn write(
        &self,
        session: &Session,
        path: PathBuf,
        bytes: &[u8],
        answers: &mut Vec<Answer>,
    ) {
        let copied = match session
            .opened()
            .and_then(|open| open.editing.audio_copy_for(&path))
        {
            Some((from, to)) => disk::copy_whole(
                &self.disk,
                disk::Transfer {
                    from: &from,
                    to: &to,
                },
            )
            .map_err(|error| format!("{} to {}: {}", from.display(), to.display(), chain(&error))),
            None => Ok(()),
        };
        let artwork = session.opened().and_then(|open| {
            open.editing
                .artwork
                .current
                .as_ref()?
                .write_for(&path, open.editing.artwork_file().as_deref())
        });
        // What the artwork's file held before, to put back when the song's own write fails.
        let before = if let Some((to, _)) = &artwork {
            let old = if self.disk.exists(to) {
                match self.disk.read(to) {
                    Ok(original_bytes) => Some(original_bytes),
                    Err(error) => {
                        answers.push(Answer::Saved(Saved::Failed(format!(
                            "{}: {}",
                            to.display(),
                            chain(&error)
                        ))));
                        return;
                    }
                }
            } else {
                None
            };
            Some((to, old))
        } else {
            None
        };
        let copied = copied.and_then(|()| match &artwork {
            Some((to, artwork_bytes)) => self.write_artwork(session, to, artwork_bytes),
            None => Ok(()),
        });
        let wrote_artwork = copied.is_ok();
        let saved = match copied.map_err(|why| (why, false)).and_then(|()| {
            disk::write_whole(&self.disk, &path, bytes).map_err(|error| {
                (
                    format!("{}: {}", path.display(), chain(&error)),
                    disk::was_published(&error),
                )
            })
        }) {
            Ok(()) => Saved::To(path),
            Err((error, published)) => {
                if wrote_artwork
                    && !published
                    && let Some((to, old)) = before
                {
                    // Best effort: the save says it failed either way.
                    drop(match old {
                        Some(old) => disk::write_whole(&self.disk, to, &old),
                        None => self.disk.remove(to),
                    });
                }
                Saved::Failed(error)
            }
        };
        answers.push(Answer::Saved(saved));
    }

    /// Takes `path`, chosen as the song's artwork, as it: a picture by its own name, or the
    /// cover in an audio file's tags.
    pub(crate) fn choose_artwork(&self, path: &Path, answers: &mut Vec<Answer>) {
        let bytes = self.disk.read(path).ok();
        let extension = path.extension().and_then(|extension| extension.to_str());
        let audio = extension.is_some_and(|extension| {
            AUDIO
                .iter()
                .any(|known| known.eq_ignore_ascii_case(extension))
        });
        if audio {
            let cover = bytes
                .map(|bytes| charter_audio::tags(bytes, extension))
                .and_then(|tags| tags.artwork)
                .and_then(|artwork| Some((artwork.extension, picture(artwork.bytes)?)));
            answers.push(Answer::ArtworkRipped {
                file: path.to_path_buf(),
                cover: cover.map(|(at, picture)| (at.to_owned(), picture)),
            });
        } else {
            answers.push(Answer::UsedArtwork {
                file: path.to_path_buf(),
                picture: bytes.and_then(picture),
            });
        }
    }

    /// Writes the song's artwork to `to`, unless a different picture the song did not name is
    /// there already, which is left alone and says why.
    fn write_artwork(&self, session: &Session, to: &Path, bytes: &[u8]) -> Result<(), String> {
        let theirs = self.disk.exists(to)
            && self.disk.read(to).map_or(true, |kept| kept != bytes)
            && !session
                .opened()
                .is_some_and(|open| open.editing.artwork.may_replace(to));
        if theirs {
            let name = to
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            return Err(format!(
                "{} already holds another picture named {name}; give the artwork another name",
                to.parent()
                    .map_or_else(String::new, |folder| folder.display().to_string())
            ));
        }
        disk::write_whole(&self.disk, to, bytes)
            .map_err(|error| format!("{}: {}", to.display(), chain(&error)))
    }

    /// Saves a song the user chose to save as `chosen` into a project folder named for it,
    /// where its audio is copied too and, later, anything worked out from it.
    pub(crate) fn save_as(
        &self,
        session: &Session,
        chosen: &Path,
        bytes: &[u8],
        answers: &mut Vec<Answer>,
    ) {
        let Some(file) = project_file(chosen) else {
            let why = format!("{} cannot name a song", chosen.display());
            answers.push(Answer::Saved(Saved::Failed(why)));
            return;
        };
        let folder = file.parent().unwrap_or_else(|| Path::new(""));
        if file != chosen && self.disk.exists(&file) {
            let why = format!(
                "{} already holds a song. Choose that file to replace it, or another name",
                folder.display()
            );
            answers.push(Answer::Saved(Saved::Failed(why)));
            return;
        }
        if let Err(error) = self.disk.make_folder(folder) {
            let why = format!("{}: {}", folder.display(), chain(&error));
            answers.push(Answer::Saved(Saved::Failed(why)));
            return;
        }
        self.write(session, file, bytes, answers);
    }

    /// Hands the window the song and its available companions, or reports a read failure.
    pub(crate) fn read_import(
        &self,
        path: &Path,
        companions: &[FileName],
        answers: &mut Vec<Answer>,
    ) {
        let bytes = match self.disk.read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                return answers.push(Answer::Refused {
                    path: path.to_path_buf(),
                    why: error.to_string(),
                    not_found: error.kind() == std::io::ErrorKind::NotFound,
                });
            }
        };
        let folder = path.parent().unwrap_or_else(|| Path::new(""));
        let mut found = std::collections::BTreeMap::new();
        for name in companions {
            let companion = folder.join(name.as_str());
            match self.disk.read(&companion) {
                Ok(companion_bytes) => {
                    found.insert(name.clone(), companion_bytes);
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return answers.push(Answer::Refused {
                        path: companion,
                        why: error.to_string(),
                        not_found: false,
                    });
                }
            }
        }
        answers.push(Answer::ImportedSong {
            path: path.to_path_buf(),
            bytes,
            companions: found,
        });
    }

    /// Hands the text of the file at `path` to the import timing window.
    pub(crate) fn read_timing(&self, path: &Path, answers: &mut Vec<Answer>) {
        match self.disk.read(path) {
            Ok(bytes) => answers.push(Answer::TimingFileRead {
                text: String::from_utf8_lossy(&bytes).into_owned(),
            }),
            Err(error) => {
                let why = format!("{}: {}", path.display(), chain(&error));
                answers.push(Answer::TimingFileFailed { why });
            }
        }
    }

    /// Offer a previous run's recoverable work or report why it cannot be read.
    pub(crate) fn recover(
        &mut self,
        plugins: &'static [&'static dyn charter_plugin::RulesetPlugin],
        answers: &mut Vec<Answer>,
    ) {
        match self.recovery.recover(&self.disk, plugins) {
            Ok(Some(kept)) => answers.push(Answer::Recovered {
                kept: Box::new(kept),
            }),
            Ok(None) => {}
            Err(why) => answers.push(Answer::Failed { why }),
        }
    }
}

/// Prepare all files beside their destinations before publishing. The main track publishes last.
fn write_export(
    disk: &(impl Disk + ?Sized),
    ffmpeg: Option<&Path>,
    path: &Path,
    bytes: &[u8],
    beside: &[(PathBuf, Vec<u8>)],
    resources: &[(PathBuf, PathBuf, SongResource)],
) -> ExportResult {
    let destinations: Vec<&Path> = std::iter::once(path)
        .chain(beside.iter().map(|(to, _)| to.as_path()))
        .chain(resources.iter().map(|(_, to, _)| to.as_path()))
        .collect();
    let stages: Vec<PathBuf> = destinations
        .iter()
        .map(|to| disk::partial_path(to))
        .collect();
    let nested: Vec<PathBuf> = resources
        .iter()
        .map(|(_, to, _)| disk::partial_path(&disk::partial_path(to)))
        .collect();
    let mut distinct = std::collections::HashSet::new();
    if destinations.iter().any(|to| !distinct.insert(*to))
        || stages.iter().chain(&nested).any(|stage| {
            !distinct.insert(stage.as_path()) || resources.iter().any(|(from, _, _)| from == stage)
        })
    {
        return Err((
            path.to_path_buf(),
            "export paths overlap another output or a staging file".to_owned(),
        ));
    }
    for (destination, stage) in destinations.iter().zip(&stages) {
        if let Some(folder) = destination.parent()
            && let Err(error) = disk.make_folder(folder)
        {
            return Err((folder.to_path_buf(), chain(&error).to_string()));
        }
        if disk.exists(stage) {
            return Err((
                stage.clone(),
                "an unfinished export already holds this staging file".to_owned(),
            ));
        }
    }
    for stage in &nested {
        if disk.exists(stage) {
            return Err((
                stage.clone(),
                "an unfinished export already holds this staging file".to_owned(),
            ));
        }
    }
    let prepare = || -> Result<(), (PathBuf, String)> {
        let mut stage_iter = stages.iter();
        let Some(main_stage) = stage_iter.next() else {
            return Err((path.to_path_buf(), "export has no destination".to_owned()));
        };
        disk.write(main_stage, bytes)
            .map_err(|error| (path.to_path_buf(), chain(&error).to_string()))?;
        for ((to, data), stage) in beside.iter().zip(stage_iter.by_ref()) {
            disk.write(stage, data)
                .map_err(|error| (to.clone(), chain(&error).to_string()))?;
        }
        for ((from, to, resource), stage) in resources.iter().zip(stage_iter) {
            let transfer = disk::Transfer { from, to: stage };
            let result = match resource {
                SongResource::Audio | SongResource::Artwork => disk::copy_over(disk, transfer),
                SongResource::M4aAudio => disk::m4a_over(disk, ffmpeg, transfer),
                SongResource::SquareArtwork { side } => {
                    disk::square_artwork_over(disk, transfer, *side)
                }
            };
            result.map_err(|error| (to.clone(), chain(&error).to_string()))?;
        }
        Ok(())
    };
    if let Err((place, why)) = prepare() {
        return Err((place, cleanup_export_stages(disk, &stages, &nested, why)));
    }
    // ponytail: multi-file renames cannot be atomic. Assets publish before the main track; a
    // failed rename may leave mixed versions. A journal is needed for rollback.
    for (destination, stage) in destinations
        .iter()
        .zip(&stages)
        .skip(1)
        .chain(destinations.iter().zip(&stages).take(1))
    {
        if let Err(error) = disk.rename(disk::Transfer {
            from: stage,
            to: destination,
        }) {
            return Err((
                (*destination).to_path_buf(),
                cleanup_export_stages(
                    disk,
                    &stages,
                    &nested,
                    format!(
                        "{}; some export files may have been replaced",
                        chain(&error)
                    ),
                ),
            ));
        }
    }
    Ok(())
}

/// Remove only stages that were absent at preflight, retaining the original export failure.
fn cleanup_export_stages(
    disk: &(impl Disk + ?Sized),
    stages: &[PathBuf],
    nested: &[PathBuf],
    mut why: String,
) -> String {
    for pending in nested.iter().chain(stages) {
        match disk.remove(pending) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                why = format!(
                    "{why}; cleanup failed for {}: {error}; leftover stage may block retry",
                    pending.display()
                );
            }
        }
    }
    why
}

/// Report a completed or failed export through the session's ticketed answer.
fn finish_export(ticket: Ticket, path: PathBuf, result: ExportResult, answers: &mut Vec<Answer>) {
    match result {
        Ok(()) => answers.push(Answer::ExportWritten { ticket, path }),
        Err((failed, why)) => answers.push(Answer::ExportFailed {
            ticket,
            path: failed,
            why,
        }),
    }
}

/// `dialog` offering a filter for each of `formats`, a name and its extensions.
fn filtered(dialog: rfd::FileDialog, formats: &[(String, Vec<String>)]) -> rfd::FileDialog {
    formats.iter().fold(dialog, |dialog, (name, extensions)| {
        dialog.add_filter(name, extensions)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drained_answer_batches_reach_the_model_in_order() {
        let fixture = crate::test_support::host(disk::memory::Memory::default());
        let mut host = Host {
            session: fixture.session,
            service: fixture.service,
            window: Window::new(),
        };
        let mut answers = vec![
            Answer::Failed {
                why: "first".into(),
            },
            Answer::Failed {
                why: "second".into(),
            },
        ];
        #[expect(
            clippy::iter_with_drain,
            reason = "the first delivery keeps the buffer for the next batch"
        )]
        host.dispatch_answers(answers.drain(..));
        assert_eq!(host.session.message(), Some("second"));
        answers.push(Answer::Failed {
            why: "later".into(),
        });
        host.dispatch_answers(answers);
        assert_eq!(host.session.message(), Some("later"));
    }

    fn three_tickets() -> [Ticket; 3] {
        let mut session = Session::default();
        std::array::from_fn(|_| {
            session.update(Action::InstallFfmpeg);
            let requests = session.take_requests();
            let [Request::InstallFfmpeg { ticket }] = requests.as_slice() else {
                panic!("expected an installer request");
            };
            let current = *ticket;
            session.answer(Answer::Ffmpeg {
                ticket: current,
                result: charter_session::InstallJob::Failed {
                    why: "offline".to_owned(),
                },
            });
            current
        })
    }

    #[test]
    fn a_completed_clipboard_read_delivers_text_to_only_its_request() {
        let ticket = crate::test_support::ticket();
        let (send, receive) = std::sync::mpsc::channel();
        send.send(Some("clipboard notes".to_owned())).unwrap();
        let mut activity = ClipboardActivity {
            window: None,
            phase: ClipboardPhase::Reading { ticket, receive },
        };
        let mut answers = Vec::new();
        assert!(!activity.poll(&mut answers));
        assert!(matches!(activity.phase, ClipboardPhase::Idle));
        assert!(matches!(answers.as_slice(), [Answer::ClipboardRead {
            ticket: got, text: Some(text)
        }] if *got == ticket && text == "clipboard notes"));
    }

    #[test]
    fn a_disconnected_clipboard_worker_reports_failure_after_local_fallback() {
        let ticket = crate::test_support::ticket();
        let (send, receive) = std::sync::mpsc::channel();
        drop(send);
        let mut activity = ClipboardActivity {
            window: None,
            phase: ClipboardPhase::Reading { ticket, receive },
        };
        let mut answers = Vec::new();
        assert!(!activity.poll(&mut answers));
        assert!(!activity.poll(&mut answers));
        assert!(matches!(
            answers.as_slice(),
            [
                Answer::ClipboardRead { ticket: got, text: None },
                Answer::Failed { why },
            ] if *got == ticket && why.contains("clipboard worker stopped")
        ));
    }

    #[test]
    fn an_empty_native_clipboard_uses_the_local_copy() {
        let ticket = crate::test_support::ticket();
        let (send, receive) = std::sync::mpsc::channel();
        send.send(Some(String::new())).unwrap();
        let mut activity = ClipboardActivity {
            window: None,
            phase: ClipboardPhase::Reading { ticket, receive },
        };
        let mut answers = Vec::new();
        assert!(!activity.poll(&mut answers));
        assert!(matches!(
            answers.as_slice(),
            [Answer::ClipboardRead {
                ticket: got,
                text: None,
            }] if *got == ticket
        ));
    }

    #[test]
    fn a_pending_clipboard_read_keeps_its_identity_until_result_arrives() {
        let ticket = crate::test_support::ticket();
        let (send, receive) = std::sync::mpsc::channel();
        let mut activity = ClipboardActivity {
            window: None,
            phase: ClipboardPhase::Reading { ticket, receive },
        };
        let mut answers = Vec::new();
        assert!(activity.poll(&mut answers));
        assert!(answers.is_empty());
        send.send(Some("notes".to_owned())).unwrap();
        assert!(!activity.poll(&mut answers));
        assert!(matches!(answers.as_slice(), [Answer::ClipboardRead {
            ticket: got, text: Some(text)
        }] if *got == ticket && text == "notes"));
    }

    #[test]
    fn cancelling_a_native_read_waits_for_the_worker_and_discards_its_result() {
        let ticket = crate::test_support::ticket();
        let (send, receive) = std::sync::mpsc::channel();
        let mut activity = ClipboardActivity {
            window: None,
            phase: ClipboardPhase::Reading { ticket, receive },
        };
        assert_eq!(activity.ticket(), Some(ticket));
        activity.cancel();
        assert!(
            activity.is_running(),
            "the old worker still owns its receiver"
        );
        assert_eq!(activity.ticket(), None);
        send.send(Some("stale".to_owned())).unwrap();
        let mut answers = Vec::new();
        assert!(activity.poll(&mut answers), "the sender has not exited yet");
        drop(send);
        assert!(!activity.poll(&mut answers));
        assert!(answers.is_empty());
        assert!(!activity.is_running());
    }

    #[test]
    fn a_replacement_waits_for_the_old_native_worker_to_exit() {
        let next = crate::test_support::ticket();
        let (send, receive) = std::sync::mpsc::channel();
        let mut activity = ClipboardActivity {
            window: None,
            phase: ClipboardPhase::Stopping {
                receive,
                next: Some(next),
            },
        };
        let mut answers = Vec::new();
        assert_eq!(activity.ticket(), Some(next));
        send.send(Some("stale".to_owned())).unwrap();
        assert!(activity.poll(&mut answers));
        assert!(answers.is_empty());
        drop(send);
        assert!(
            activity.poll(&mut answers),
            "replacement is now ready to answer"
        );
        assert!(answers.is_empty());
        assert!(!activity.poll(&mut answers));
        assert!(matches!(answers.as_slice(), [Answer::ClipboardRead {
            ticket: got, text: None,
        }] if *got == next));
    }

    #[test]
    fn repeated_replacements_coalesce_to_the_latest_ticket_without_starting_another_worker() {
        let [old, replaced, latest] = three_tickets();
        let (send, receive) = std::sync::mpsc::channel();
        let mut activity = ClipboardActivity {
            window: None,
            phase: ClipboardPhase::Reading {
                ticket: old,
                receive,
            },
        };
        activity.start(replaced);
        activity.start(latest);
        assert_eq!(activity.ticket(), Some(latest));
        send.send(Some("old clipboard".to_owned())).unwrap();
        let mut answers = Vec::new();
        assert!(activity.poll(&mut answers));
        assert!(answers.is_empty());
        drop(send);
        assert!(activity.poll(&mut answers));
        assert!(!activity.poll(&mut answers));
        assert!(matches!(answers.as_slice(), [Answer::ClipboardRead {
            ticket: got, text: None,
        }] if *got == latest));
    }

    #[test]
    fn a_headless_clipboard_uses_local_copy_without_spawning_a_native_worker() {
        let ticket = crate::test_support::ticket();
        let mut activity = ClipboardActivity::default();
        activity.start(ticket);
        assert!(matches!(activity.phase, ClipboardPhase::Unavailable { .. }));
        let mut answers = Vec::new();
        assert!(!activity.poll(&mut answers));
        assert!(matches!(
            answers.as_slice(),
            [Answer::ClipboardRead {
                ticket: got,
                text: None,
            }] if *got == ticket
        ));
    }

    #[test]
    fn a_disconnected_export_worker_reports_failure_and_releases_the_slot() {
        let (send, receive) = std::sync::mpsc::channel();
        drop(send);
        let ticket = crate::test_support::ticket();
        let mut export = ExportActivity::Writing {
            ticket,
            path: "/out/notes.mid".into(),
            receive,
        };
        let mut answers = Vec::new();
        assert!(!export.poll(&mut answers));
        assert!(matches!(export, ExportActivity::Idle));
        assert!(matches!(
            answers.as_slice(),
            [Answer::ExportFailed { ticket: failed, path, why }]
                if *failed == ticket && path == Path::new("/out/notes.mid")
                    && why.contains("worker stopped")
        ));
    }
}
