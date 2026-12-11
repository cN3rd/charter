//! The native host for the editor window: file dialogs, disk I/O, playback and timing search.

use std::path::{Path, PathBuf};

use charter_core::{FileName, SongResource};
use charter_session::{Action, Answer, Request, Saved, Session};
use charter_ui::Window;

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
    /// Audio playback and loading for the open song.
    pub(crate) player: Player,
    /// Finds timing from the audio, and downloads the beat tracker it needs.
    pub(crate) finder: Finder,
    /// `FFmpeg` checked for the settings page and audio export.
    pub(crate) ffmpeg: Ffmpeg,
    /// File operations, replaceable with in-memory storage in tests.
    pub(crate) disk: D,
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
    fn ui(&mut self, ui: &mut eframe::egui::Ui, _frame: &mut eframe::Frame) {
        self.session.update(Action::CheckAudio);
        self.reconcile_jobs();
        self.handle_requests();
        let mut answers = Vec::new();
        if self.service.player.update(&mut answers)
            | self.service.finder.update(&mut answers)
            | self.service.ffmpeg.update(&mut answers)
        {
            ui.ctx().request_repaint();
        }
        self.dispatch_answers(std::mem::take(&mut answers));
        if self
            .service
            .ffmpeg
            .refresh_async(&self.session, ffmpeg::installed)
        {
            ui.ctx().request_repaint();
        }
        self.dispatch_answers(std::mem::take(&mut answers));
        self.window.ui(ui, &mut self.session);
        self.reconcile_jobs();
        if self
            .service
            .ffmpeg
            .refresh_async(&self.session, ffmpeg::installed)
        {
            ui.ctx().request_repaint();
        }
        self.dispatch_answers(std::mem::take(&mut answers));
        self.handle_requests();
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
    }

    /// Deliver fully formed answers from native services through the model and view.
    pub(crate) fn dispatch_answers(&mut self, answers: Vec<Answer>) {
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
                let audio_file = session.opened().and_then(|open| open.editing.audio_file());
                let onsets = session
                    .analysis()
                    .onsets(audio_file.as_deref())
                    .map(<[_]>::to_vec);
                let decoded = self.player.decoded_for(&file, session.audio_ticket());
                self.finder.find(
                    ticket,
                    file,
                    decoded,
                    ticks_per_beat,
                    onsets,
                    tracker,
                    answers,
                );
            }
            Request::DownloadWeights { ticket } => self.finder.download(ticket, answers),
            Request::InstallFfmpeg { ticket } => {
                self.ffmpeg
                    .start(ticket, ffmpeg::native_platform(), answers);
            }
            Request::FindTimingOnCpu { ticket } => self.finder.find_on_cpu(ticket, answers),
            Request::LoadAudio { ticket, file } => {
                self.player.replace_audio(ticket, file, session, answers);
            }
            playback @ (Request::Play { .. }
            | Request::Preview { .. }
            | Request::Volume(_)
            | Request::Pause
            | Request::Seek(_)
            | Request::Rate(_)) => self.player.serve(&playback, answers),
            Request::Write { path, bytes } => self.write(session, path, &bytes, answers),
            Request::WriteExport {
                path,
                bytes,
                beside,
                resources,
            } => self.write_export(&path, &bytes, &beside, &resources, answers),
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
            Request::DropAutosave => {
                if let Err(why) = self.recovery.drop(&self.disk) {
                    answers.push(Answer::Failed { why });
                }
            }
        }
    }

    /// Write a game's export files, reporting each file that could not be written.
    fn write_export(
        &self,
        path: &Path,
        bytes: &[u8],
        beside: &[(PathBuf, Vec<u8>)],
        resources: &[(PathBuf, PathBuf, SongResource)],
        answers: &mut Vec<Answer>,
    ) {
        let disk = &self.disk;
        if let Some(folder) = path.parent()
            && let Err(error) = disk.make_folder(folder)
        {
            return answers.push(Answer::ExportFailed {
                path: folder.to_path_buf(),
                why: chain(&error).to_string(),
            });
        }
        let ffmpeg = self.ffmpeg.binary.as_deref();
        let written = std::iter::once((path, bytes))
            .chain(
                beside
                    .iter()
                    .map(|(place, made)| (place.as_path(), made.as_slice())),
            )
            .map(|(place, made)| (place, disk::write_whole(disk, place, made)))
            .chain(resources.iter().map(|(from, to, resource)| {
                let transfer = disk::Transfer { from, to };
                let result = match resource {
                    SongResource::Audio | SongResource::Artwork => disk::copy_over(disk, transfer),
                    SongResource::M4aAudio => disk::m4a_over(disk, ffmpeg, transfer),
                    SongResource::SquareArtwork { side } => {
                        disk::square_artwork_over(disk, transfer, *side)
                    }
                };
                (to.as_path(), result)
            }));
        let mut failed = false;
        for (place, result) in written {
            if let Err(error) = result {
                failed = true;
                answers.push(Answer::ExportFailed {
                    path: place.to_path_buf(),
                    why: chain(&error).to_string(),
                });
            }
        }
        if !failed {
            answers.push(Answer::ExportWritten {
                path: path.to_path_buf(),
            });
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

    /// Hands the window the song at `path` to import with those of the `companions` beside it
    /// that can be read, or says why the song could not be.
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
        // A companion missing or unreadable is one the format goes without.
        let found = companions
            .iter()
            .filter_map(|name| {
                Some((
                    name.clone(),
                    self.disk.read(&folder.join(name.as_str())).ok()?,
                ))
            })
            .collect();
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
        plugins: &'static [&'static dyn charter_core::RulesetPlugin],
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

/// `dialog` offering a filter for each of `formats`, a name and its extensions.
fn filtered(dialog: rfd::FileDialog, formats: &[(String, Vec<String>)]) -> rfd::FileDialog {
    formats.iter().fold(dialog, |dialog, (name, extensions)| {
        dialog.add_filter(name, extensions)
    })
}
