//! Host requests and asynchronous answers, independent of drawing.

use crate::{LoopRegion, Picture, Saved, TimingAssets, Tracker};
use charter_audio::{Peaks, Spectrum};
use charter_document::{FileName, ResolvedTime};
use charter_plugin::SongResource;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Identity of one asynchronous host job, minted by the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket(pub(crate) u64);

/// Something only the program hosting the window can do. The host answers a save through
/// [`Answer::Saved`], and an open by passing the file to [`Answer::Opened`].
#[derive(Debug, PartialEq)]
pub enum Request {
    /// Read platform clipboard text for one menu paste, returning a tagged answer.
    ReadClipboard {
        /// Identity of this paste request.
        ticket: Ticket,
    },
    /// Read the recent song at `path` for the songs page, answering [`Answer::Looked`].
    LookAtSong {
        /// Recent song to read.
        path: PathBuf,
    },
    /// Write `bytes`, the song as it stands, to `path`.
    Write {
        /// Destination file of the open song.
        path: PathBuf,
        /// Serialised chart document to write.
        bytes: Vec<u8>,
    },
    /// Begin loading and analysing the current song's audio, replacing any previous load.
    LoadAudio {
        /// Identity to echo with the load's answers.
        ticket: Ticket,
        /// Audio to load, or none when the song closed.
        file: Option<PathBuf>,
    },
    /// Ask where to save the song, suggesting the file name `name`, then write `bytes` there.
    SaveAs {
        /// Suggested file name for the save dialog.
        name: String,
        /// Serialised chart document to write at the chosen location.
        bytes: Vec<u8>,
    },
    /// Ask for a song to open.
    Open,
    /// Read the song at `path` and pass it to [`Answer::Opened`], or say why with
    /// [`Answer::Refused`]: a song opened before.
    OpenPath {
        /// File last used to open this song.
        path: PathBuf,
    },
    /// Ask the user for a folder to keep snapshots in, and pass it to
    /// [`Answer::UsedSnapshotFolder`].
    ChooseSnapshotFolder,
    /// Ask the user to choose an `FFmpeg` binary, and pass it to [`Answer::UsedFfmpegPath`].
    ChooseFfmpeg,
    /// Ask the user to choose a timing tracker binary, and pass it to [`Answer::UsedTrackerPath`].
    ChooseTracker {
        /// Which tracker executable the user is picking.
        tracker: Tracker,
    },
    /// Install a verified `FFmpeg` release after the user agrees.
    InstallFfmpeg {
        /// Identity to echo with installation progress and result.
        ticket: Ticket,
    },
    /// Install a verified standalone timing tracker release after the user agrees.
    InstallTracker {
        /// Identity to echo with installation progress and result.
        ticket: Ticket,
        /// Which tracker executable to install.
        tracker: Tracker,
    },
    /// Remove the kept changes: they were saved or thrown away.
    DropAutosave,
    /// Copy the song's audio from `from` to `to`, beside the song, unless a file is there. The
    /// host says through [`Answer::AudioNotCopied`] if it could not.
    CopyAudio {
        /// Original audio file.
        from: PathBuf,
        /// Destination beside the chart file.
        to: PathBuf,
    },
    /// Play the song's audio from `from` at `rate` times its speed. The host reports where it is
    /// through [`Answer::Playhead`], and says when it ends through [`Answer::PlaybackEnded`].
    /// `clicks` are the tones to mix over it, each at its time in seconds into the audio.
    /// `volumes` say how loud the audio and each kind of click play, and `looping` the interval
    /// to play over and over, if any.
    Play {
        /// Moment in the audio where playback starts.
        from: ResolvedTime,
        /// Playback speed relative to the audio's usual speed.
        rate: f64,
        /// Tones timed from the start of the audio, in seconds.
        clicks: Vec<(f64, charter_audio::Tone)>,
        /// Levels for the music and each kind of click.
        volumes: charter_audio::Volumes,
        /// Nonempty audio interval to repeat.
        looping: Option<LoopRegion>,
        /// Whether audio played faster or slower than its speed keeps its pitch.
        keep_pitch: bool,
    },
    /// Carry on playing with the audio at this volume.
    Volume(charter_audio::Gain),
    /// Pause the song's audio at its current position.
    Pause,
    /// Carry on playing from this audio moment.
    Seek(ResolvedTime),
    /// Carry on playing at this many times the audio's speed.
    Rate(f64),
    /// Play `clicks` over silence, each at its time in seconds from now, alongside anything
    /// playing: a taste of a metronome sound.
    Preview {
        /// Tones timed from now, in seconds.
        clicks: Vec<(f64, charter_audio::Tone)>,
        /// Levels for the preview's tones.
        volumes: charter_audio::Volumes,
    },
    /// Ask the user to choose an audio file for the open song, and pass it to
    /// [`Answer::UsedAudio`].
    ChooseAudio,
    /// Ask the user to choose a picture for the open song's artwork, and pass it to
    /// [`Answer::UsedArtwork`].
    ChooseArtwork,
    /// Decode `bytes`, the artwork an autosave kept, and pass the picture to
    /// [`Answer::ArtworkRestored`].
    DecodeArtwork {
        /// Picture bytes kept in the autosave.
        bytes: Vec<u8>,
    },
    /// Read and decode the picture at `file`, the song's artwork, and pass it to
    /// [`Answer::ArtworkRead`].
    ReadArtwork {
        /// Artwork file named by the song.
        file: PathBuf,
    },
    /// Ask the user to choose a file holding timing in another program's format, such as a
    /// `.osu` file, and pass its text to [`Answer::TimingFileRead`].
    ChooseTimingFile,
    /// Read the tags of the audio file at `file`, and pass them to [`Answer::TagsRead`].
    ReadTags {
        /// Audio file whose title and artist tags should be read.
        file: PathBuf,
    },
    /// Find the timing of the audio in `file` at `ticks_per_beat` and pass it to
    /// [`TimingJob::Found`], or call [`TimingJob::DownloadNeeded`] when the tracker executable
    /// and/or model weights are not there yet.
    FindTiming {
        /// Identity to echo in every result of this search.
        ticket: Ticket,
        /// Audio to analyse for beats.
        file: PathBuf,
        /// Resolution of the song receiving the timing.
        ticks_per_beat: charter_document::TicksPerBeat,
        /// The model to find it with.
        tracker: Tracker,
    },
    /// Ask the user for a song in one of `formats`, each a name and the extensions its files end
    /// in, and pass its path and bytes to [`Answer::ImportedSong`] with those of the `companions`
    /// found beside it, by name.
    ChooseImport {
        /// Formats a plugin reads songs from, with their extensions.
        formats: Vec<(String, Vec<String>)>,
        /// Files a format reads beside the song's, by name, such as `info.plist`.
        companions: Vec<FileName>,
    },
    /// Ask where to write the open song in one of `formats`, suggesting the name `name`, and pass
    /// the path to [`Answer::ExportedSong`].
    ChooseExport {
        /// Suggested file name, without an extension.
        name: String,
        /// Formats the song's plugin writes, with their extensions.
        formats: Vec<(String, Vec<String>)>,
    },
    /// Write `bytes`, the open song in another program's format, to `path`, the files `beside` it
    /// and the song's own resources, each from its file to its place. The host confirms every
    /// write through [`Answer::ExportWritten`] or says what failed through [`Answer::ExportFailed`].
    WriteExport {
        /// Identity to echo in the export answer.
        ticket: Ticket,
        /// Destination of the main file.
        path: PathBuf,
        /// The exported file.
        bytes: Vec<u8>,
        /// Files made beside it, each with its place.
        beside: Vec<(PathBuf, Vec<u8>)>,
        /// The song's files written beside it: source, destination and handling the plugin asks
        /// of the host.
        resources: Vec<(PathBuf, PathBuf, SongResource)>,
    },
    /// Download the missing tracker binary and/or model weights, the user having agreed, telling
    /// [`TimingJob::DownloadProgress`] how far it has got, then find the timing asked for.
    DownloadWeights {
        /// Identity of the search waiting for these weights.
        ticket: Ticket,
    },
    /// Find the timing asked for on the CPU, the user having agreed after
    /// [`TimingJob::GpuMissing`].
    FindTimingOnCpu {
        /// Identity of the search waiting for the CPU.
        ticket: Ticket,
    },
}

/// What the host did about a [`Request`], or noticed without being asked. The host hands each one
/// to `Window::answer`, the one way anything reaches the window from outside it.
///
/// A variant carries its data owned, since the window keeps most of it. Background results
/// require a ticket and a result type identifying the job that produced them.
#[derive(Debug)]
pub enum Answer {
    /// Platform clipboard text for a requested menu paste, or none if unavailable.
    ClipboardRead {
        /// Identity of the request that initiated the read.
        ticket: Ticket,
        /// Text read, or none to use notes copied within the session.
        text: Option<String>,
    },
    /// Progress or result of an automatic timing search.
    Timing {
        /// Identity of the search that produced the result.
        ticket: Ticket,
        /// What the finder reported.
        result: TimingJob,
    },
    /// Progress or result of loading audio and analysing it.
    Audio {
        /// Identity of the load that produced the result.
        ticket: Ticket,
        /// What the decoder reported.
        result: AudioJob,
    },
    /// Progress or result of installing `FFmpeg`.
    Ffmpeg {
        /// Identity of the installation that produced the result.
        ticket: Ticket,
        /// What the installer reported.
        result: InstallJob,
    },
    /// Progress or result of installing a standalone timing tracker executable.
    TrackerInstall {
        /// Identity of the installation that produced the result.
        ticket: Ticket,
        /// Tracker being installed.
        tracker: Tracker,
        /// What the installer reported.
        result: InstallJob,
    },
    /// The song in `path` was read, holding `bytes`.
    Opened {
        /// File the song was read from.
        path: PathBuf,
        /// The song as it was stored.
        bytes: Vec<u8>,
    },
    /// The recent song at `path` was read for the songs page, or why it could not be.
    Looked {
        /// Recent song that was read.
        path: PathBuf,
        /// What the file holds, or why it could not be read.
        bytes: Result<Vec<u8>, String>,
    },
    /// No song was named to open at startup, so the demo song stands in.
    OpenedDemo,
    /// A save finished, for better or worse.
    Saved(Saved),
    /// A recovery file was parsed and is ready to offer the user.
    Recovered {
        /// The recovered song and its file identity.
        kept: Box<charter_editor::recovery::Kept>,
    },
    /// The host wrote and synced this revision's recovery file to the platform's supported extent.
    Autosaved {
        /// Identity of the open song when it was planned.
        generation: u64,
        /// Revision written.
        revision: u64,
    },
    /// The host wrote and synced this revision's dated snapshot to the platform's supported extent.
    Snapshotted {
        /// Identity of the open song when it was planned.
        generation: u64,
        /// Revision written.
        revision: u64,
    },
    /// A host operation failed; display its explanation without changing the song.
    Failed {
        /// Explanation to show.
        why: String,
    },
    /// The file at `path` could not be opened, because `why`.
    Refused {
        /// File that would not open.
        path: PathBuf,
        /// What stopped it, in the user's words.
        why: String,
        /// Whether the host's read failed because the file was not found.
        not_found: bool,
    },
    /// The song's audio is `file` from now on.
    UsedAudio {
        /// Audio file the song now plays.
        file: PathBuf,
    },
    /// Playback (not decoding) of `file` failed because `why`.
    PlaybackFailed {
        /// Audio file that could not be played.
        file: PathBuf,
        /// Why playback failed.
        why: String,
    },
    /// The audio could not be copied beside the saved song, because `why`.
    AudioNotCopied {
        /// What stopped it, in the user's words.
        why: String,
    },
    /// `file`'s tags named its `title` and `artist`, where it carried them.
    TagsRead {
        /// Audio file the tags were read from.
        file: PathBuf,
        /// Title the tags gave, if any.
        title: Option<String>,
        /// Artist the tags gave, if any.
        artist: Option<String>,
    },
    /// Playback reached the end of the audio, or was stopped.
    PlaybackEnded,
    /// Playback is this many seconds into the audio.
    Playhead(f64),
    /// Snapshots go in `folder` from now on.
    UsedSnapshotFolder {
        /// Folder the user chose for snapshots.
        folder: PathBuf,
    },
    /// A song in another program's format was read from `path`, holding `bytes`, with the
    /// `companions` found beside it.
    ImportedSong {
        /// File the song was read from.
        path: PathBuf,
        /// The song as that program stored it.
        bytes: Vec<u8>,
        /// Files read beside it, by name.
        companions: BTreeMap<FileName, Vec<u8>>,
    },
    /// The user chose `path` to export the song to.
    ExportedSong {
        /// Destination the user chose.
        path: PathBuf,
    },
    /// All of the exported song's files were written.
    ExportWritten {
        /// Identity of the export being acknowledged.
        ticket: Ticket,
        /// Destination of the main exported file.
        path: PathBuf,
    },
    /// The song could not be exported to `path`, because `why`.
    ExportFailed {
        /// Identity of the export being acknowledged.
        ticket: Ticket,
        /// Destination that would not take it.
        path: PathBuf,
        /// What stopped it, in the user's words.
        why: String,
    },
    /// `file` held `picture`, or no artwork the host could read.
    ArtworkRead {
        /// Artwork file that was read.
        file: PathBuf,
        /// The picture, where it decoded.
        picture: Option<Picture>,
    },
    /// `file`'s audio held `cover`, its extension and picture, where it carried one.
    ArtworkRipped {
        /// Audio file the cover was taken from.
        file: PathBuf,
        /// The cover's extension and picture, where it had one.
        cover: Option<(String, Picture)>,
    },
    /// `file`'s audio held `picture`, to be saved with the `extension` given.
    ArtworkEmbedded {
        /// Audio file the picture was taken from.
        file: PathBuf,
        /// Extension to save the picture under.
        extension: String,
        /// The picture itself.
        picture: Picture,
    },
    /// An undone artwork change put `picture` back, where it decoded.
    ArtworkRestored {
        /// The picture, where it decoded.
        picture: Option<Picture>,
    },
    /// The song's artwork is `file` from now on, holding `picture` where it decoded.
    UsedArtwork {
        /// Artwork file the song now shows.
        file: PathBuf,
        /// The picture, where it decoded.
        picture: Option<Picture>,
    },
    /// A timing file was read, holding `text`.
    TimingFileRead {
        /// The timing file's contents.
        text: String,
    },
    /// A timing file would not be read, because `why`.
    TimingFileFailed {
        /// What stopped it, in the user's words.
        why: String,
    },
    /// `FFmpeg` was looked for and found at `binary`, or not found at all.
    FfmpegFound {
        /// Where `FFmpeg` is, if anywhere.
        binary: Option<PathBuf>,
    },
    /// `FFmpeg` is the binary at `path` from now on.
    UsedFfmpegPath {
        /// Binary the user chose.
        path: PathBuf,
    },
    /// A timing tracker binary was looked for and found at `binary`, or not found at all.
    TrackerFound {
        /// Tracker that was probed.
        tracker: Tracker,
        /// Where its executable is, if anywhere.
        binary: Option<PathBuf>,
    },
    /// A timing tracker uses the binary at `path` from now on.
    UsedTrackerPath {
        /// Tracker the user configured.
        tracker: Tracker,
        /// Binary the user chose.
        path: PathBuf,
    },
}

/// Progress and outcome of one automatic timing search.
#[derive(Debug)]
pub enum TimingJob {
    /// Timing found, or why the search failed.
    Found(Result<charter_document::Timing, String>),
    /// The search was refused before starting.
    Refused {
        /// Why the host could not start it.
        why: String,
    },
    /// Share of the search completed, from zero to one.
    FindingProgress(f32),
    /// The tracker executable and/or model weights must be downloaded before searching.
    DownloadNeeded(TimingAssets),
    /// Share of the binary/weights download completed, from zero to one.
    DownloadProgress(f32),
    /// The model needs permission to run on the CPU.
    GpuMissing,
}

/// Progress and outcome of decoding and analysing one audio file.
#[derive(Debug)]
pub enum AudioJob {
    /// The file was decoded and runs for `seconds`.
    Ready {
        /// Decoded audio file.
        file: PathBuf,
        /// Duration of the decoded audio.
        seconds: f64,
    },
    /// The file could not be decoded.
    Failed {
        /// Audio file the host could not decode.
        file: PathBuf,
        /// Why decoding failed.
        why: String,
    },
    /// Waveform peaks were measured.
    WaveformReady {
        /// Audio file the peaks belong to.
        file: PathBuf,
        /// Peaks to draw.
        peaks: Arc<Peaks>,
    },
    /// Frequency analysis was measured.
    SpectrumReady {
        /// Audio file the spectrum belongs to.
        file: PathBuf,
        /// Spectrum to draw.
        spectrum: Arc<Spectrum>,
    },
    /// Transients were detected.
    OnsetsReady {
        /// Audio file the onsets belong to.
        file: PathBuf,
        /// Onsets to draw and to time against.
        onsets: Arc<[charter_audio::Onset]>,
    },
}

/// Progress and outcome of installing an external executable (`FFmpeg`, `beatthis-cli`, or
/// `timingator-cli`).
#[derive(Debug)]
pub enum InstallJob {
    /// The release could not be installed.
    Failed {
        /// Why installation failed.
        why: String,
    },
    /// The release was installed.
    Installed {
        /// Where the installed binary went.
        path: PathBuf,
    },
    /// Share of the release downloaded, from zero to one.
    Progress(f32),
}
