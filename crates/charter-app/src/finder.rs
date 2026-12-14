//! Finding a song's timing from its audio, off the window's thread: standalone `beatthis-cli` /
//! `timingator-cli` release binaries and model weights downloaded once the user agrees, then
//! either `beatthis-cli`'s beats with a tempo map fitted to them, or `timingator-cli`'s timing
//! points.

use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};

use charter_audio::{Mono, Onset, SampleRate, Track};
use charter_document::Timing;
use charter_document::{BeatLength, ResolvedTime, Section, TicksPerBeat};
use charter_session::{
    Answer, InstallJob, Session, Ticket, TimingAssets, TimingJob, Tracker, TrackerHelp,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::binary::{
    Install, InstallProgress, InstallUpdate, Platform, Probe, ProbeUpdate, activate_staged,
    background_command, cleanup_partials, copy_verified, download_share, extract_tar_gz_binary,
    extract_zip_binary, installed_with_dirs, native_platform, parse_release_tag,
    parse_sha256sums_entry, publish_binary, set_executable, sha256_hex,
};
use crate::report::chain;

/// Maximum stderr bytes retained from a tracker subprocess for error reporting.
const MAX_STDERR_BYTES: u64 = 64 * 1024;
/// Sample rate expected by `beatthis-cli` (22.05 kHz).
const BEATTHIS_SAMPLE_RATE: u32 = 22_050;
/// Sample rate expected by `timingator-cli` (16 kHz).
const MAPPERATORINATOR_SAMPLE_RATE: u32 = 16_000;

/// GitHub repository and packaging constants for one standalone tracker executable.
struct ReleaseSpec {
    /// GitHub `owner/repo` publishing multiplatform releases and `SHA256SUMS.txt`.
    repo: &'static str,
    /// Folder name inside charter's data directory and Unix binary name.
    cli_name: &'static str,
    /// Windows binary name.
    windows_cli_name: &'static str,
    /// Approximate download size shown in confirmation dialogs.
    approx_size: &'static str,
}

/// Published release specification for `tracker`.
const fn release_spec(tracker: Tracker) -> ReleaseSpec {
    match tracker {
        Tracker::BeatThis => ReleaseSpec {
            repo: "cN3rd/beatthis-cli",
            cli_name: "beatthis-cli",
            windows_cli_name: "beatthis-cli.exe",
            approx_size: "about 3 MB",
        },
        Tracker::Mapperatorinator => ReleaseSpec {
            repo: "cN3rd/timingator-cli",
            cli_name: "timingator-cli",
            windows_cli_name: "timingator-cli.exe",
            approx_size: "about 22 MB",
        },
    }
}

/// Archive container format for a multiplatform release asset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArchiveKind {
    /// Linux and macOS `.tar.gz` release archive.
    TarGz,
    /// Windows `.zip` release archive.
    Zip,
}

/// Multiplatform release asset selector for a given `(platform, arch)` target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ReleaseAsset {
    /// Filename suffix matched against `SHA256SUMS.txt`.
    suffix: &'static str,
    /// Archive container format.
    archive: ArchiveKind,
    /// Whether this target uses `.exe` executable names.
    windows: bool,
}

impl ReleaseAsset {
    /// Binary filename for `tracker` on this asset's platform.
    const fn binary_name(self, tracker: Tracker) -> &'static str {
        let spec = release_spec(tracker);
        if self.windows {
            spec.windows_cli_name
        } else {
            spec.cli_name
        }
    }
}

/// Published GitHub release asset for `(platform, arch)`, when prebuilt binaries exist.
fn release_asset(platform: Platform, arch: &str) -> Option<ReleaseAsset> {
    match (platform, arch) {
        (Platform::Linux, "x86_64") => Some(ReleaseAsset {
            suffix: "-linux-x86_64.tar.gz",
            archive: ArchiveKind::TarGz,
            windows: false,
        }),
        (Platform::MacOs, "aarch64") => Some(ReleaseAsset {
            suffix: "-macos-aarch64.tar.gz",
            archive: ArchiveKind::TarGz,
            windows: false,
        }),
        (Platform::Windows, "x86_64") => Some(ReleaseAsset {
            suffix: "-windows-x86_64.zip",
            archive: ArchiveKind::Zip,
            windows: true,
        }),
        (Platform::Linux | Platform::MacOs | Platform::Windows | Platform::Other, _) => None,
    }
}

/// Executable filename for `tracker` on this host platform.
const fn executable(tracker: Tracker) -> &'static str {
    let spec = release_spec(tracker);
    if cfg!(target_os = "windows") {
        spec.windows_cli_name
    } else {
        spec.cli_name
    }
}

/// Human-readable display name for `tracker`.
const fn tracker_name(tracker: Tracker) -> &'static str {
    match tracker {
        Tracker::BeatThis => "Beat This!",
        Tracker::Mapperatorinator => "Mapperatorinator",
    }
}

/// Installation help this host offers for `tracker` on `(platform, arch)`.
fn tracker_help(tracker: Tracker, platform: Platform, arch: &str) -> TrackerHelp {
    let spec = release_spec(tracker);
    if release_asset(platform, arch).is_some() {
        TrackerHelp {
            text: format!(
                "Download {} ({}) from github.com/{} into charter's data folder? Nothing about \
                 your songs is sent. If {} is elsewhere, set its path in Settings > Sounds.",
                spec.cli_name, spec.approx_size, spec.repo, spec.cli_name
            ),
            downloadable: true,
        }
    } else {
        TrackerHelp {
            text: format!(
                "No prebuilt {} download is available for this system. Build it from \
                 github.com/{} and set its path in Settings > Sounds.",
                spec.cli_name, spec.repo
            ),
            downloadable: false,
        }
    }
}

/// Installation help this host offers for `tracker`.
pub(crate) fn native_help(tracker: Tracker) -> TrackerHelp {
    tracker_help(tracker, native_platform(), std::env::consts::ARCH)
}

/// Probe for a working standalone executable for `tracker`, checking `configured`, the directory
/// beside `charter`, charter's data folder, and then `PATH`.
pub(crate) fn installed(
    tracker: Tracker,
    configured: &str,
    data_folder: Option<&Path>,
) -> Option<PathBuf> {
    let mut extra = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        extra.push(dir.to_path_buf());
    }
    if let Some(folder) = data_folder {
        extra.push(folder.join(release_spec(tracker).cli_name));
    }
    installed_with_dirs(configured, executable(tracker), "--version", extra)
}

/// Message shown when a standalone tracker binary cannot be found and no prebuilt release exists.
fn missing_binary_message(tracker: Tracker) -> String {
    let spec = release_spec(tracker);
    format!(
        "{} was not found beside charter or on the PATH, and no prebuilt download is available \
         for this system; build it from github.com/{} and set its path in Settings > Sounds",
        executable(tracker),
        spec.repo
    )
}

/// Shared handle letting cancellation kill a running tracker subprocess immediately without
/// blocking the window thread or racing against startup.
#[derive(Clone, Default)]
struct ChildHandle(Arc<Mutex<ChildSlot>>);

/// Synchronized subprocess slot paired with its cancellation flag.
#[derive(Default)]
struct ChildSlot {
    /// Whether cancellation was already requested before or after spawning.
    cancelled: bool,
    /// Running child process, present while stdout is being read.
    child: Option<Child>,
}

impl ChildHandle {
    /// Register `child`, or immediately kill and reap it if cancellation already fired.
    fn register(&self, mut child: Child) -> bool {
        let Ok(mut slot) = self.0.lock() else {
            drop(child.kill());
            drop(child.wait());
            return false;
        };
        if slot.cancelled {
            drop(slot);
            drop(child.kill());
            drop(child.wait());
            return false;
        }
        slot.child = Some(child);
        true
    }

    /// Mark cancelled and send an immediate OS kill to any live child process.
    fn kill(&self) {
        if let Ok(mut slot) = self.0.lock() {
            slot.cancelled = true;
            if let Some(child) = slot.child.as_mut() {
                drop(child.kill());
            }
        }
    }

    /// Take the child out of the shared slot and wait for it to exit.
    fn take_and_wait(&self) -> io::Result<Option<ExitStatus>> {
        let child = self.0.lock().ok().and_then(|mut slot| slot.child.take());
        child.map(|mut child| child.wait()).transpose()
    }
}

/// Where each model's weights come from, the file they are kept in and their published SHA-256.
/// Beat This!'s are its authors' `final0`, the one the reference uses by default;
/// Mapperatorinator's are its V32 model pruned to what timing reads.
struct Source {
    /// Download URL.
    url: &'static str,
    /// Name in the data folder.
    file_name: &'static str,
    /// Published SHA-256 in lowercase hex.
    sha256: &'static str,
}

/// The published source of `tracker`'s weights.
const fn source(tracker: Tracker) -> Source {
    match tracker {
        Tracker::BeatThis => Source {
            url: "https://cloud.cp.jku.at/public.php/dav/files/7ik4RrBKTS273gp/final0.ckpt",
            file_name: "beat_this-final0.ckpt",
            sha256: "8c328b45f59d8dd3dff219253ff6a8d6482be57d0133a29140e2febbf8eb8331",
        },
        Tracker::Mapperatorinator => Source {
            url: "https://huggingface.co/cnf3rd/timingator-v32-f16-gguf/resolve/main/timingator-v32-f16.gguf",
            file_name: "timingator-v32-f16.gguf",
            sha256: "8554fca86c384d633442205a20f48b1072a1c842d82e2346bfc80e0811fd2792",
        },
    }
}

/// A song to time with a model.
struct Job {
    /// Identity of the request this work belongs to.
    ticket: Ticket,
    /// Song audio.
    file: PathBuf,
    /// Native-rate source shared with the player, if its current load was already decoded.
    decoded: Option<Arc<Track>>,
    /// Chart resolution.
    ticks_per_beat: TicksPerBeat,
    /// Already found audio onsets, if any.
    onsets: Option<Vec<Onset>>,
    /// Model to use.
    tracker: Tracker,
    /// Configured path override for `tracker` when the search was requested.
    configured: String,
}

/// The one timing job pending or running in the finder.
#[derive(Default)]
enum State {
    /// No job is pending or running.
    #[default]
    Idle,
    /// Waiting for permission to download the missing tracker binary and/or model weights.
    NeedsDownload {
        /// Pending search job.
        job: Job,
        /// Which artifacts must be downloaded before running.
        assets: TimingAssets,
    },
    /// Downloading the missing tracker binary and/or model weights for the job.
    Downloading {
        /// Job to start after the artifacts are stored.
        job: Job,
        /// Which artifacts this worker is downloading.
        assets: TimingAssets,
        /// Progress and result from the download worker.
        work: Receiver<Progress>,
        /// Cancellation of this worker.
        cancelled: Arc<AtomicBool>,
    },
    /// Waiting for permission to run on the CPU.
    NeedsCpu(Job),
    /// Finding the timing on a worker running the tracker subprocess.
    Finding {
        /// Identity of the active request.
        ticket: Ticket,
        /// Progress and result of the search.
        work: Receiver<Progress>,
        /// Cooperative cancellation flag.
        cancelled: Arc<AtomicBool>,
        /// Handle to terminate the tracker child process immediately on cancel.
        process: ChildHandle,
    },
    /// Cancelled work still owns the worker until it disconnects.
    Stopping {
        /// Identity retained until the cancelled worker exits.
        ticket: Ticket,
        /// Worker channel retained to prevent overlap.
        work: Receiver<Progress>,
        /// The cancelled worker's own flag.
        cancelled: Arc<AtomicBool>,
        /// Handle to any running tracker subprocess.
        process: Option<ChildHandle>,
    },
}

/// What a thread of the finder has to say.
enum Progress {
    /// This share of the download has arrived.
    Downloaded(f32),
    /// A missing tracker executable was installed during a timing download.
    BinaryInstalled {
        /// Tracker that was installed.
        tracker: Tracker,
        /// Path to the newly verified executable in charter's data folder.
        path: PathBuf,
    },
    /// The needed artifacts are in place, or why they are not.
    Ready(Result<(), String>),
    /// Finding the timing is this share of the way done.
    Finding(f32),
    /// There is no graphics card to run this job on, so it waits for the user to allow the CPU.
    NoGpu(Job),
    /// The timing found, or why none was.
    Found(Result<Timing, String>),
}

/// Probe and standalone Settings installer for one external timing tracker executable.
#[derive(Debug, Default)]
struct TrackerTool {
    /// Resolution of the configured executable.
    probe: Probe,
    /// Standalone release installation requested from Settings > Sounds.
    install: Install,
}

/// Finds timing when the session asks, a job at a time.
#[derive(Default)]
pub(crate) struct Finder {
    /// The data folder the releases and weights are kept in, when the user's is known.
    folder: Option<PathBuf>,
    /// Probe and standalone installer for `beatthis-cli`.
    beatthis: TrackerTool,
    /// Probe and standalone installer for `timingator-cli`.
    mapperatorinator: TrackerTool,
    /// The current timing job, if any.
    state: State,
}

impl Drop for Finder {
    fn drop(&mut self) {
        self.cancel();
        self.beatthis.install.cancel();
        self.mapperatorinator.install.cancel();
    }
}

impl std::fmt::Debug for Finder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Finder")
            .field("folder", &self.folder)
            .field(
                "busy",
                &matches!(
                    &self.state,
                    State::Downloading { .. } | State::Finding { .. } | State::Stopping { .. }
                ),
            )
            .finish_non_exhaustive()
    }
}

impl Finder {
    /// Probe changed tracker binary settings on worker threads; polling `update` delivers answers.
    pub(crate) fn refresh_async(&mut self, session: &Session) -> bool {
        let settings = session.settings();
        let bt_folder = self.folder.clone();
        let mp_folder = self.folder.clone();
        self.beatthis
            .probe
            .start(&settings.beatthis_path, move |configured| {
                installed(Tracker::BeatThis, configured, bt_folder.as_deref())
            })
            | self.mapperatorinator.probe.start(
                &settings.mapperatorinator_path,
                move |configured| {
                    installed(Tracker::Mapperatorinator, configured, mp_folder.as_deref())
                },
            )
    }

    /// Tool state for `tracker`.
    const fn tool(&self, tracker: Tracker) -> &TrackerTool {
        match tracker {
            Tracker::BeatThis => &self.beatthis,
            Tracker::Mapperatorinator => &self.mapperatorinator,
        }
    }

    /// Mutable tool state for `tracker`.
    const fn tool_mut(&mut self, tracker: Tracker) -> &mut TrackerTool {
        match tracker {
            Tracker::BeatThis => &mut self.beatthis,
            Tracker::Mapperatorinator => &mut self.mapperatorinator,
        }
    }

    /// Identity of the standalone Settings installation active for `tracker`, if any.
    pub(crate) const fn install_ticket(&self, tracker: Tracker) -> Option<Ticket> {
        self.tool(tracker).install.ticket()
    }

    /// Cancel a standalone Settings installation for `tracker`, retaining its worker until exit.
    pub(crate) fn cancel_install(&mut self, tracker: Tracker) {
        self.tool_mut(tracker).install.cancel();
    }

    /// Whether the timing search's own download worker is currently installing `tracker`'s binary.
    fn is_downloading_binary(&self, tracker: Tracker) -> bool {
        matches!(
            &self.state,
            State::Downloading {
                job,
                assets: TimingAssets::Binary | TimingAssets::Both,
                ..
            } if job.tracker == tracker
        )
    }

    /// Install the published GitHub release for `tracker` on `platform` after the user agreed in
    /// Settings > Sounds.
    pub(crate) fn install_tracker(
        &mut self,
        ticket: Ticket,
        tracker: Tracker,
        platform: Platform,
        answers: &mut Vec<Answer>,
    ) {
        let cli = release_spec(tracker).cli_name;
        if self.tool(tracker).install.ticket().is_some() || self.is_downloading_binary(tracker) {
            answers.push(Answer::TrackerInstall {
                ticket,
                tracker,
                result: InstallJob::Failed {
                    why: format!("a {cli} installation is already running"),
                },
            });
            return;
        }
        if self.tool(tracker).probe.binary().is_some() {
            answers.push(Answer::TrackerInstall {
                ticket,
                tracker,
                result: InstallJob::Failed {
                    why: format!("{cli} is already available"),
                },
            });
            return;
        }
        let Some(asset) = release_asset(platform, std::env::consts::ARCH) else {
            answers.push(Answer::TrackerInstall {
                ticket,
                tracker,
                result: InstallJob::Failed {
                    why: format!("no {cli} download is available for this system"),
                },
            });
            return;
        };
        let Some(folder) = self.folder.clone() else {
            answers.push(Answer::TrackerInstall {
                ticket,
                tracker,
                result: InstallJob::Failed {
                    why: format!("charter has no data folder to keep {cli} in"),
                },
            });
            return;
        };
        if let Err(why) =
            self.tool_mut(tracker)
                .install
                .start(ticket, cli, move |send, cancelled| {
                    fetch_and_install_release(
                        tracker,
                        asset,
                        &folder,
                        |share| send.send(InstallProgress::Downloaded(share)).is_ok(),
                        cancelled,
                    )
                })
        {
            answers.push(Answer::TrackerInstall {
                ticket,
                tracker,
                result: InstallJob::Failed { why },
            });
            return;
        }
        answers.push(Answer::TrackerInstall {
            ticket,
            tracker,
            result: InstallJob::Progress(0.0),
        });
    }

    /// Resolve the executable for `tracker`, reusing a completed probe for `configured` or
    /// probing on demand.
    fn resolve_binary(&self, tracker: Tracker, configured: &str) -> Option<PathBuf> {
        self.tool(tracker).probe.resolve_or(configured, |path| {
            installed(tracker, path, self.folder.as_deref())
        })
    }

    /// Identity of the pending or running job.
    pub(crate) const fn ticket(&self) -> Option<Ticket> {
        match &self.state {
            State::Idle => None,
            State::NeedsDownload { job, .. }
            | State::NeedsCpu(job)
            | State::Downloading { job, .. } => Some(job.ticket),
            State::Finding { ticket, .. } | State::Stopping { ticket, .. } => Some(*ticket),
        }
    }

    /// Ask the worker to stop, killing any running tracker subprocess immediately, and retain the
    /// worker until it disconnects.
    pub(crate) fn cancel(&mut self) {
        match std::mem::take(&mut self.state) {
            State::Finding {
                ticket,
                work,
                cancelled,
                process,
            } => {
                cancelled.store(true, Ordering::Relaxed);
                process.kill();
                self.state = State::Stopping {
                    ticket,
                    work,
                    cancelled,
                    process: Some(process),
                };
            }
            State::Downloading {
                job: Job { ticket, .. },
                work,
                cancelled,
                ..
            } => {
                cancelled.store(true, Ordering::Relaxed);
                self.state = State::Stopping {
                    ticket,
                    work,
                    cancelled,
                    process: None,
                };
            }
            State::Stopping {
                ticket,
                work,
                cancelled,
                process,
            } => {
                cancelled.store(true, Ordering::Relaxed);
                if let Some(handle) = &process {
                    handle.kill();
                }
                self.state = State::Stopping {
                    ticket,
                    work,
                    cancelled,
                    process,
                };
            }
            State::Idle | State::NeedsDownload { .. } | State::NeedsCpu(_) => {}
        }
    }

    /// Drain an abandoned worker without delivering results from its old ticket.
    fn reap_stopping(&mut self) {
        if matches!(&self.state, State::Stopping { work, .. } if {
            loop {
                match work.try_recv() {
                    Ok(_) => {}
                    Err(TryRecvError::Disconnected) => break true,
                    Err(TryRecvError::Empty) => break false,
                }
            }
        }) {
            self.state = State::Idle;
        }
    }

    /// A finder keeping the releases and weights in `folder`.
    pub(crate) fn new(folder: Option<PathBuf>) -> Self {
        Self {
            folder,
            beatthis: TrackerTool::default(),
            mapperatorinator: TrackerTool::default(),
            state: State::Idle,
        }
    }

    /// Where `tracker`'s weights are kept, or tells the host there is nowhere to keep them.
    fn weights(
        &self,
        ticket: Ticket,
        tracker: Tracker,
        answers: &mut Vec<Answer>,
    ) -> Option<PathBuf> {
        let folder = self.folder.as_ref();
        if folder.is_none() {
            answers.push(Answer::Timing {
                ticket,
                result: TimingJob::Found(Err(
                    "charter has no data folder to keep the beat tracker in".into(),
                )),
            });
        }
        folder.map(|folder| folder.join(source(tracker).file_name))
    }

    /// Starts finding the timing of the audio in `file` at `ticks_per_beat` with `tracker`, with
    /// the `onsets` already found in it, or asks the host to let the weights download first.
    #[expect(
        clippy::too_many_arguments,
        reason = "the host supplies the decoded track and configured binary path alongside the request parameters"
    )]
    pub(crate) fn find(
        &mut self,
        ticket: Ticket,
        file: PathBuf,
        decoded: Option<Arc<Track>>,
        ticks_per_beat: TicksPerBeat,
        onsets: Option<Vec<Onset>>,
        tracker: Tracker,
        configured: String,
        answers: &mut Vec<Answer>,
    ) {
        self.reap_stopping();
        if self.ticket() == Some(ticket) {
            return;
        }
        if matches!(
            &self.state,
            State::Downloading { .. } | State::Finding { .. } | State::Stopping { .. }
        ) {
            answers.push(Answer::Timing {
                ticket,
                result: TimingJob::Refused {
                    why: "a timing search is already running".to_owned(),
                },
            });
            return;
        }
        self.start(
            Job {
                ticket,
                file,
                decoded,
                ticks_per_beat,
                onsets,
                tracker,
                configured,
            },
            false,
            answers,
        );
    }

    /// Finds the timing waiting on the user's agreement to run on the CPU.
    pub(crate) fn find_on_cpu(&mut self, ticket: Ticket, answers: &mut Vec<Answer>) {
        self.reap_stopping();
        if self.ticket() == Some(ticket) && !matches!(self.state, State::NeedsCpu(_)) {
            return;
        }
        if matches!(self.state, State::Stopping { .. }) {
            answers.push(Answer::Timing {
                ticket,
                result: TimingJob::Refused {
                    why: "a timing search is already running".to_owned(),
                },
            });
            return;
        }
        match std::mem::take(&mut self.state) {
            State::NeedsCpu(job) if job.ticket == ticket => self.start(job, true, answers),
            State::NeedsCpu(job) => {
                self.state = State::NeedsCpu(job);
                answers.push(Answer::Timing {
                    ticket,
                    result: TimingJob::Refused {
                        why: "no CPU run is waiting".to_owned(),
                    },
                });
            }
            state @ (State::Idle
            | State::NeedsDownload { .. }
            | State::Downloading { .. }
            | State::Finding { .. }
            | State::Stopping { .. }) => {
                self.state = state;
                answers.push(Answer::Timing {
                    ticket,
                    result: TimingJob::Refused {
                        why: "no CPU run is waiting".to_owned(),
                    },
                });
            }
        }
    }

    /// Starts finding the timing `job` asks for, on the CPU when `on_cpu` and otherwise on the
    /// graphics card when its model wants one, or asks the host to download the missing tracker
    /// executable and/or model weights first.
    fn start(&mut self, job: Job, on_cpu: bool, answers: &mut Vec<Answer>) {
        self.start_on(
            job,
            on_cpu,
            native_platform(),
            std::env::consts::ARCH,
            answers,
        );
    }

    /// Platform-parameterised core of [`Self::start`] for unit testing unsupported targets.
    fn start_on(
        &mut self,
        job: Job,
        on_cpu: bool,
        platform: Platform,
        arch: &str,
        answers: &mut Vec<Answer>,
    ) {
        let Some(weights) = self.weights(job.ticket, job.tracker, answers) else {
            return;
        };
        let binary = self.resolve_binary(job.tracker, &job.configured);
        let weights_ready = weights.exists();
        match (binary, weights_ready) {
            (Some(binary), true) => self.launch_search(job, binary, weights, on_cpu),
            (None, _) if release_asset(platform, arch).is_none() => {
                answers.push(Answer::Timing {
                    ticket: job.ticket,
                    result: TimingJob::Found(Err(missing_binary_message(job.tracker))),
                });
            }
            (binary, weights_ready) => {
                let assets = match (binary.is_some(), weights_ready) {
                    (false, false) => TimingAssets::Both,
                    (false, true) => TimingAssets::Binary,
                    (true, false | true) => TimingAssets::Weights,
                };
                let ticket = job.ticket;
                self.state = State::NeedsDownload { job, assets };
                answers.push(Answer::Timing {
                    ticket,
                    result: TimingJob::DownloadNeeded(assets),
                });
            }
        }
    }

    /// Spawn the timing worker thread once both binary and weights are verified on disk.
    fn launch_search(&mut self, job: Job, binary: PathBuf, weights: PathBuf, on_cpu: bool) {
        let ticket = job.ticket;
        let (send, receive) = std::sync::mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let process = ChildHandle::default();
        let worker_cancelled = Arc::clone(&cancelled);
        let worker_process = process.clone();
        std::thread::spawn(move || {
            if worker_cancelled.load(Ordering::Relaxed)
                || send.send(Progress::Finding(0.0)).is_err()
            {
                return;
            }
            let tell = |share| {
                !worker_cancelled.load(Ordering::Relaxed)
                    && send.send(Progress::Finding(share)).is_ok()
            };
            let found = match job.tracker {
                Tracker::BeatThis => beatthis_timing(
                    &binary,
                    &job.file,
                    job.decoded.as_ref(),
                    &weights,
                    job.ticks_per_beat,
                    job.onsets,
                    &worker_process,
                    &worker_cancelled,
                ),
                Tracker::Mapperatorinator => match mapperatorinator_timing(
                    &binary,
                    &job.file,
                    job.decoded.as_ref(),
                    &weights,
                    job.ticks_per_beat,
                    on_cpu,
                    tell,
                    &worker_process,
                    &worker_cancelled,
                ) {
                    MapperOutcome::Timing(result) => result,
                    MapperOutcome::NoGpu => {
                        if !worker_cancelled.load(Ordering::Relaxed) {
                            drop(send.send(Progress::NoGpu(job)));
                        }
                        return;
                    }
                },
            };
            if !worker_cancelled.load(Ordering::Relaxed) {
                drop(send.send(Progress::Found(found)));
            }
        });
        self.state = State::Finding {
            ticket,
            work: receive,
            cancelled,
            process,
        };
    }

    /// Downloads the waiting song's missing tracker executable and/or model weights, the user
    /// having agreed, then finds its timing.
    pub(crate) fn download(&mut self, ticket: Ticket, answers: &mut Vec<Answer>) {
        self.reap_stopping();
        if self.ticket() == Some(ticket) && !matches!(self.state, State::NeedsDownload { .. }) {
            return;
        }
        if matches!(self.state, State::Stopping { .. }) {
            answers.push(Answer::Timing {
                ticket,
                result: TimingJob::Refused {
                    why: "a timing search is already running".to_owned(),
                },
            });
            return;
        }
        let (job, assets) = match std::mem::take(&mut self.state) {
            State::NeedsDownload { job, assets } if job.ticket == ticket => (job, assets),
            State::NeedsDownload { job, assets } => {
                self.state = State::NeedsDownload { job, assets };
                answers.push(Answer::Timing {
                    ticket,
                    result: TimingJob::Refused {
                        why: "no download is waiting".to_owned(),
                    },
                });
                return;
            }
            state @ (State::Idle
            | State::Downloading { .. }
            | State::NeedsCpu(_)
            | State::Finding { .. }
            | State::Stopping { .. }) => {
                let why = if matches!(
                    &state,
                    State::Downloading { .. } | State::Finding { .. } | State::Stopping { .. }
                ) {
                    "a timing search is already running"
                } else {
                    "no download is waiting"
                };
                self.state = state;
                answers.push(Answer::Timing {
                    ticket,
                    result: TimingJob::Refused {
                        why: why.to_owned(),
                    },
                });
                return;
            }
        };
        let tracker = job.tracker;
        let needs_binary = matches!(assets, TimingAssets::Binary | TimingAssets::Both);
        if needs_binary && self.tool(tracker).install.ticket().is_some() {
            let cli = release_spec(tracker).cli_name;
            self.state = State::NeedsDownload { job, assets };
            answers.push(Answer::Timing {
                ticket,
                result: TimingJob::Refused {
                    why: format!("a {cli} installation is already running"),
                },
            });
            return;
        }
        let release = if needs_binary {
            let Some(asset) = release_asset(native_platform(), std::env::consts::ARCH) else {
                answers.push(Answer::Timing {
                    ticket: job.ticket,
                    result: TimingJob::Found(Err(missing_binary_message(tracker))),
                });
                return;
            };
            Some(asset)
        } else {
            None
        };
        let (Some(weights), Some(folder)) = (
            self.weights(job.ticket, tracker, answers),
            self.folder.clone(),
        ) else {
            self.state = State::NeedsDownload { job, assets };
            return;
        };
        let (send, receive) = std::sync::mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        std::thread::spawn(move || {
            run_download_worker(
                tracker,
                assets,
                release,
                &folder,
                &weights,
                &send,
                &worker_cancelled,
            );
        });
        self.state = State::Downloading {
            job,
            assets,
            work: receive,
            cancelled,
        };
    }

    /// Poll one tracker's probe and standalone Settings installer, emitting their answers.
    fn poll_tool(tool: &mut TrackerTool, tracker: Tracker, answers: &mut Vec<Answer>) -> bool {
        let checking = match tool.probe.poll() {
            ProbeUpdate::Idle => false,
            ProbeUpdate::Checking => true,
            ProbeUpdate::Resolved(binary) => {
                if binary.is_some() {
                    tool.install.cancel();
                }
                answers.push(Answer::TrackerFound { tracker, binary });
                false
            }
            ProbeUpdate::Stopped => {
                answers.push(Answer::TrackerFound {
                    tracker,
                    binary: None,
                });
                answers.push(Answer::Failed {
                    why: format!(
                        "the {} binary probe stopped before reporting its result",
                        tracker_name(tracker)
                    ),
                });
                false
            }
        };
        let installing = loop {
            match tool.install.poll() {
                InstallUpdate::Progress(ticket, share) => {
                    if tool.probe.binary().is_none() {
                        answers.push(Answer::TrackerInstall {
                            ticket,
                            tracker,
                            result: InstallJob::Progress(share),
                        });
                    }
                }
                InstallUpdate::Finished(ticket, Ok(path)) => {
                    if let Some(binary) = tool.probe.binary() {
                        answers.push(Answer::TrackerFound {
                            tracker,
                            binary: Some(binary.to_path_buf()),
                        });
                    } else {
                        answers.push(Answer::TrackerInstall {
                            ticket,
                            tracker,
                            result: InstallJob::Installed { path },
                        });
                    }
                    break false;
                }
                InstallUpdate::Finished(ticket, Err(why)) => {
                    answers.push(Answer::TrackerInstall {
                        ticket,
                        tracker,
                        result: InstallJob::Failed { why },
                    });
                    break false;
                }
                InstallUpdate::Running => break true,
                InstallUpdate::Idle => break false,
            }
        };
        checking | installing
    }

    /// Passes on what the finder's probe, installer and worker threads have to say. Says whether
    /// any background work is still running, so the window keeps drawing its progress.
    pub(crate) fn update(&mut self, answers: &mut Vec<Answer>) -> bool {
        let tools_busy = Self::poll_tool(&mut self.beatthis, Tracker::BeatThis, answers)
            | Self::poll_tool(
                &mut self.mapperatorinator,
                Tracker::Mapperatorinator,
                answers,
            );
        self.reap_stopping();
        if matches!(self.state, State::Stopping { .. }) {
            return true;
        }
        let ticket = match &self.state {
            State::Downloading { job, .. } => job.ticket,
            State::Finding { ticket, .. } => *ticket,
            State::Idle
            | State::NeedsDownload { .. }
            | State::NeedsCpu(_)
            | State::Stopping { .. } => {
                return tools_busy;
            }
        };
        loop {
            let received = match &self.state {
                State::Downloading { work, .. } | State::Finding { work, .. } => work.try_recv(),
                State::Idle
                | State::NeedsDownload { .. }
                | State::NeedsCpu(_)
                | State::Stopping { .. } => return tools_busy,
            };
            match received {
                Ok(Progress::Downloaded(share)) => answers.push(Answer::Timing {
                    ticket,
                    result: TimingJob::DownloadProgress(share),
                }),
                Ok(Progress::BinaryInstalled { tracker, path }) => {
                    if let State::Downloading { job, .. } = &mut self.state {
                        job.configured = path.to_string_lossy().into_owned();
                    }
                    answers.push(Answer::UsedTrackerPath { tracker, path });
                }
                Ok(Progress::Finding(share)) => answers.push(Answer::Timing {
                    ticket,
                    result: TimingJob::FindingProgress(share),
                }),
                Ok(Progress::NoGpu(job)) => {
                    self.state = State::NeedsCpu(job);
                    answers.push(Answer::Timing {
                        ticket,
                        result: TimingJob::GpuMissing,
                    });
                    return tools_busy;
                }
                Ok(Progress::Ready(Ok(()))) => {
                    if let State::Downloading { job, .. } = std::mem::take(&mut self.state) {
                        self.start(job, false, answers);
                    }
                    return true;
                }
                Ok(Progress::Ready(Err(why))) => {
                    self.state = State::Idle;
                    answers.push(Answer::Timing {
                        ticket,
                        result: TimingJob::Found(Err(format!(
                            "the beat tracker did not download: {why}"
                        ))),
                    });
                    return tools_busy;
                }
                Ok(Progress::Found(found)) => {
                    self.state = State::Idle;
                    answers.push(Answer::Timing {
                        ticket,
                        result: TimingJob::Found(found),
                    });
                    return tools_busy;
                }
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => {
                    self.state = State::Idle;
                    answers.push(Answer::Timing {
                        ticket,
                        result: TimingJob::Found(Err("the timing finder stopped".into())),
                    });
                    return tools_busy;
                }
            }
        }
    }
}

/// Command invoking `beatthis` with `weights`, reading a WAV stream from stdin.
fn beatthis_command(binary: &Path, weights: &Path) -> Command {
    let mut command = background_command(binary);
    command
        .arg("--weights")
        .arg(weights)
        .arg("--audio")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// Command invoking `mapperatorinator` with `weights` and progress lines, reading WAV from stdin.
fn mapperatorinator_command(binary: &Path, weights: &Path, on_cpu: bool) -> Command {
    let mut command = background_command(binary);
    command
        .arg("--weights")
        .arg(weights)
        .arg("--audio")
        .arg("-")
        .arg("--device")
        .arg(if on_cpu { "cpu" } else { "gpu" })
        .arg("--progress")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// Write mono `samples` at `sample_rate` Hz as a standard 32-bit IEEE float RIFF/WAVE stream.
#[expect(
    clippy::little_endian_bytes,
    reason = "RIFF/WAVE headers and sample payloads are little-endian by specification"
)]
fn write_wav_f32(out: &mut impl Write, sample_rate: u32, samples: &[f32]) -> io::Result<()> {
    let data_bytes = u32::try_from(samples.len().saturating_mul(4)).unwrap_or(u32::MAX);
    let riff_bytes = if data_bytes == u32::MAX {
        u32::MAX
    } else {
        data_bytes.saturating_add(36)
    };
    let byte_rate = sample_rate.saturating_mul(4);
    out.write_all(b"RIFF")?;
    out.write_all(&riff_bytes.to_le_bytes())?;
    out.write_all(b"WAVE")?;
    out.write_all(b"fmt ")?;
    out.write_all(&16_u32.to_le_bytes())?;
    out.write_all(&3_u16.to_le_bytes())?;
    out.write_all(&1_u16.to_le_bytes())?;
    out.write_all(&sample_rate.to_le_bytes())?;
    out.write_all(&byte_rate.to_le_bytes())?;
    out.write_all(&4_u16.to_le_bytes())?;
    out.write_all(&32_u16.to_le_bytes())?;
    out.write_all(b"data")?;
    out.write_all(&data_bytes.to_le_bytes())?;
    for sample in samples {
        out.write_all(&sample.to_le_bytes())?;
    }
    out.flush()
}

/// Mix `track` to mono and resample it to `target_hz` for an external model executable.
fn resampled_mono(track: &Track, target_hz: u32) -> Result<Mono, String> {
    let rate = SampleRate::new(target_hz)
        .ok_or_else(|| format!("invalid target sample rate: {target_hz}"))?;
    track
        .to_mono()
        .resampled(rate)
        .map_err(|why| chain(&why).to_string())
}

/// Stream `mono` as WAV on a background thread so stdin writes cannot deadlock stdout/stderr reads.
fn spawn_wav_writer(stdin: std::process::ChildStdin, mono: Mono) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut writer = BufWriter::new(stdin);
        drop(write_wav_f32(
            &mut writer,
            mono.rate().get(),
            mono.samples(),
        ));
    })
}

/// JSON output emitted by `beatthis`.
#[derive(Debug, Deserialize, PartialEq)]
struct BeatsResponse {
    /// Beat times in seconds.
    beats: Vec<f64>,
    /// Downbeat times in seconds.
    downbeats: Vec<f64>,
}

/// One uninherited osu! timing point emitted by `mapperatorinator`.
#[derive(Debug, Deserialize, PartialEq)]
struct TimingPointWire {
    /// Offset from the start of audio in microseconds.
    offset_us: i64,
    /// Beat duration in milliseconds.
    ms_per_beat: f64,
    /// Beats per measure.
    meter: i64,
}

/// Window progress counts emitted by `mapperatorinator`.
#[derive(Debug, Deserialize, PartialEq, Eq)]
struct ProgressCounts {
    /// Windows decoded so far.
    done: usize,
    /// Total windows to decode.
    total: usize,
}

/// One NDJSON line emitted by `mapperatorinator`.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(untagged)]
enum MapperLine {
    /// Progress update while decoding windows.
    Progress {
        /// Counts of decoded and total windows.
        progress: ProgressCounts,
    },
    /// GPU inference was requested without a hardware graphics card.
    NoGpu {
        /// Always `true`.
        no_gpu: bool,
    },
    /// Final fused timing points.
    Points {
        /// Timing points in song order.
        points: Vec<TimingPointWire>,
    },
}

/// Outcome of reading `mapperatorinator`'s stdout stream.
#[derive(Debug, PartialEq)]
enum MapperStream {
    /// Model finished with timing points.
    Points(Vec<TimingPointWire>),
    /// Model reported no usable hardware GPU.
    NoGpu,
    /// Stream stopped early due to cancellation.
    Cancelled,
}

/// Outcome of running the `mapperatorinator` subprocess.
enum MapperOutcome {
    /// Found timing or error message.
    Timing(Result<Timing, String>),
    /// GPU unavailable; caller should prompt before retrying on CPU.
    NoGpu,
}

/// Parse `beatthis-cli`'s stdout JSON payload.
fn parse_beatthis_output(stdout: &str) -> Result<BeatsResponse, String> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err("beatthis-cli produced no output".to_owned());
    }
    serde_json::from_str(trimmed)
        .map_err(|why| format!("beatthis-cli returned unreadable output: {why}"))
}

/// Read NDJSON lines from `timingator-cli` until timing points or a no-GPU marker.
fn read_mapperatorinator_stream(
    reader: impl BufRead,
    mut on_progress: impl FnMut(f32) -> bool,
) -> Result<MapperStream, String> {
    let count = |windows: usize| u64::try_from(windows).unwrap_or(u64::MAX);
    let mut final_points = None;
    for line in reader.lines() {
        let line = line.map_err(|why| format!("reading timingator-cli output: {why}"))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<MapperLine>(trimmed)
            .map_err(|why| format!("timingator-cli returned unreadable output: {why}"))?
        {
            MapperLine::Progress { progress } => {
                if progress.total > 0
                    && !on_progress(download_share(count(progress.done), count(progress.total)))
                {
                    return Ok(MapperStream::Cancelled);
                }
            }
            MapperLine::NoGpu { no_gpu: true } => return Ok(MapperStream::NoGpu),
            MapperLine::NoGpu { no_gpu: false } => {}
            MapperLine::Points { points } => final_points = Some(points),
        }
    }
    final_points
        .map(MapperStream::Points)
        .ok_or_else(|| "timingator-cli exited without reporting timing points".to_owned())
}

/// Drain `reader` completely so a child never blocks on stderr, retaining up to `MAX_STDERR_BYTES`.
fn read_bounded_stderr(mut reader: impl Read) -> String {
    let mut kept = Vec::new();
    drop(
        reader
            .by_ref()
            .take(MAX_STDERR_BYTES)
            .read_to_end(&mut kept),
    );
    drop(io::copy(&mut reader, &mut io::sink()));
    String::from_utf8_lossy(&kept).into_owned()
}

/// Format an unsuccessful subprocess exit, preferring its stderr explanation when present.
fn format_process_failure(name: &str, status: ExitStatus, stderr: &str) -> String {
    let detail = stderr.trim();
    if detail.is_empty() {
        format!("{name} exited with {status}")
    } else {
        detail.to_owned()
    }
}

/// Audio from the current host load, or a fresh decode if the player is still loading.
fn track_for(
    file: &Path,
    decoded: Option<Arc<Track>>,
    read: impl FnOnce(&Path) -> io::Result<Vec<u8>>,
) -> Result<Arc<Track>, String> {
    if let Some(track) = decoded {
        return Ok(track);
    }
    let bytes = read(file).map_err(|why| format!("{}: {}", file.display(), chain(&why)))?;
    let extension = file.extension().and_then(|extension| extension.to_str());
    Track::decode(bytes, extension)
        .map(Arc::new)
        .map_err(|why| chain(&why).to_string())
}

/// Run `beatthis` on mono 22.05 kHz WAV piped over stdin, then fit a tempo map to its beats.
#[expect(
    clippy::too_many_arguments,
    reason = "worker coordinates subprocess lifecycle, optional decoded track, and autotiming inputs"
)]
fn beatthis_timing(
    binary: &Path,
    file: &Path,
    decoded: Option<&Arc<Track>>,
    weights: &Path,
    ticks_per_beat: TicksPerBeat,
    onsets: Option<Vec<Onset>>,
    process: &ChildHandle,
    cancelled: &AtomicBool,
) -> Result<Timing, String> {
    if cancelled.load(Ordering::Relaxed) {
        return Err("timing search cancelled".into());
    }
    let track = track_for(file, decoded.cloned(), |path| std::fs::read(path))?;
    let mono = resampled_mono(&track, BEATTHIS_SAMPLE_RATE)?;
    if cancelled.load(Ordering::Relaxed) {
        return Err("timing search cancelled".into());
    }
    let mut child = beatthis_command(binary, weights)
        .spawn()
        .map_err(|why| format!("{}: {}", binary.display(), chain(&why)))?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| "beatthis-cli stdin was not captured".to_owned())?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "beatthis-cli stdout was not captured".to_owned())?;
    let stderr_reader = child
        .stderr
        .take()
        .ok_or_else(|| "beatthis-cli stderr was not captured".to_owned())?;
    if !process.register(child) {
        return Err("timing search cancelled".into());
    }
    let stdin_thread = spawn_wav_writer(stdin, mono);
    let stderr_thread = std::thread::spawn(move || read_bounded_stderr(stderr_reader));
    let mut raw_stdout = String::new();
    let read_result = stdout.read_to_string(&mut raw_stdout);
    let status = process
        .take_and_wait()
        .map_err(|why| format!("waiting for beatthis-cli: {}", chain(&why)))?
        .ok_or_else(|| "beatthis-cli stopped unexpectedly".to_owned())?;
    drop(stdin_thread.join());
    let stderr = stderr_thread.join().unwrap_or_default();
    if cancelled.load(Ordering::Relaxed) {
        return Err("timing search cancelled".into());
    }
    read_result.map_err(|why| format!("reading beatthis-cli output: {}", chain(&why)))?;
    if !status.success() {
        return Err(format_process_failure("beatthis-cli", status, &stderr));
    }
    let beats = parse_beatthis_output(&raw_stdout)?;
    let marked: Vec<_> = beats
        .beats
        .iter()
        .map(|&seconds| charter_autotiming::Beat {
            seconds,
            downbeat: beats
                .downbeats
                .iter()
                .any(|&down| (down - seconds).abs() < 1e-3),
        })
        .collect();
    let onsets = onsets.unwrap_or_else(|| charter_audio::onsets(&track));
    charter_autotiming::estimate(&marked, &onsets, ticks_per_beat)
        .map_err(|why| chain(&why).to_string())?
        .map(|found| found.timing)
        .ok_or_else(|| "the audio has too few beats to fit a tempo to".to_owned())
}

/// Run `mapperatorinator` on mono 16 kHz WAV piped over stdin, streaming progress and sections.
#[expect(
    clippy::too_many_arguments,
    reason = "worker coordinates subprocess lifecycle, optional decoded track, device choice, and progress callback"
)]
fn mapperatorinator_timing(
    binary: &Path,
    file: &Path,
    decoded: Option<&Arc<Track>>,
    weights: &Path,
    ticks_per_beat: TicksPerBeat,
    on_cpu: bool,
    mut progress: impl FnMut(f32) -> bool,
    process: &ChildHandle,
    cancelled: &AtomicBool,
) -> MapperOutcome {
    if cancelled.load(Ordering::Relaxed) {
        return MapperOutcome::Timing(Err("timing search cancelled".into()));
    }
    let track = match track_for(file, decoded.cloned(), |path| std::fs::read(path)) {
        Ok(track) => track,
        Err(why) => return MapperOutcome::Timing(Err(why)),
    };
    let mono = match resampled_mono(&track, MAPPERATORINATOR_SAMPLE_RATE) {
        Ok(mono) => mono,
        Err(why) => return MapperOutcome::Timing(Err(why)),
    };
    if cancelled.load(Ordering::Relaxed) {
        return MapperOutcome::Timing(Err("timing search cancelled".into()));
    }
    let mut child = match mapperatorinator_command(binary, weights, on_cpu).spawn() {
        Ok(child) => child,
        Err(why) => {
            return MapperOutcome::Timing(Err(format!("{}: {}", binary.display(), chain(&why))));
        }
    };
    let Some(stdin) = child.stdin.take() else {
        drop(child.kill());
        drop(child.wait());
        return MapperOutcome::Timing(Err("timingator-cli stdin was not captured".to_owned()));
    };
    let Some(stdout) = child.stdout.take() else {
        drop(child.kill());
        drop(child.wait());
        return MapperOutcome::Timing(Err("timingator-cli stdout was not captured".to_owned()));
    };
    let Some(stderr_reader) = child.stderr.take() else {
        drop(child.kill());
        drop(child.wait());
        return MapperOutcome::Timing(Err("timingator-cli stderr was not captured".to_owned()));
    };
    if !process.register(child) {
        return MapperOutcome::Timing(Err("timing search cancelled".into()));
    }
    let stdin_thread = spawn_wav_writer(stdin, mono);
    let stderr_thread = std::thread::spawn(move || read_bounded_stderr(stderr_reader));
    let stream = read_mapperatorinator_stream(BufReader::new(stdout), |share| {
        !cancelled.load(Ordering::Relaxed) && progress(share)
    });
    if matches!(stream, Ok(MapperStream::Cancelled)) {
        process.kill();
    }
    let status = match process.take_and_wait() {
        Ok(Some(status)) => status,
        Ok(None) => {
            drop(stdin_thread.join());
            drop(stderr_thread.join());
            return MapperOutcome::Timing(Err("timingator-cli stopped unexpectedly".to_owned()));
        }
        Err(why) => {
            drop(stdin_thread.join());
            drop(stderr_thread.join());
            return MapperOutcome::Timing(Err(format!(
                "waiting for timingator-cli: {}",
                chain(&why)
            )));
        }
    };
    drop(stdin_thread.join());
    let stderr = stderr_thread.join().unwrap_or_default();
    if cancelled.load(Ordering::Relaxed) {
        return MapperOutcome::Timing(Err("timing search cancelled".into()));
    }
    if matches!(stream, Ok(MapperStream::NoGpu)) {
        return MapperOutcome::NoGpu;
    }
    if !status.success() {
        return MapperOutcome::Timing(Err(format_process_failure(
            "timingator-cli",
            status,
            &stderr,
        )));
    }
    let points = match stream {
        Ok(MapperStream::Points(points)) => points,
        Ok(MapperStream::NoGpu) => return MapperOutcome::NoGpu,
        Ok(MapperStream::Cancelled) => {
            return MapperOutcome::Timing(Err("timing search cancelled".into()));
        }
        Err(why) => return MapperOutcome::Timing(Err(why)),
    };
    let sections = match sections(&points) {
        Ok(sections) => sections,
        Err(why) => return MapperOutcome::Timing(Err(why)),
    };
    MapperOutcome::Timing(
        charter_document::sectioned(&sections, ticks_per_beat)
            .map(|made| made.timing)
            .map_err(|why| match why {
                charter_document::SectionError::Empty => {
                    "the model found no timing in the audio".to_owned()
                }
                charter_document::SectionError::OutOfRange(_) => why.to_string(),
            }),
    )
}

/// Mapperatorinator's osu! timing points as the sections of a tempo map.
fn sections(points: &[TimingPointWire]) -> Result<Vec<Section>, String> {
    points
        .iter()
        .map(|point| {
            let meter = u16::try_from(point.meter)
                .ok()
                .and_then(std::num::NonZeroU16::new)
                .ok_or_else(|| format!("the model found a bar of {} beats", point.meter))?;
            #[expect(
                clippy::as_conversions,
                clippy::cast_precision_loss,
                reason = "microsecond offsets of a song are far inside f64's exact range"
            )]
            let seconds = point.offset_us as f64 / 1e6;
            let start = ResolvedTime::from_seconds(seconds)
                .ok_or_else(|| format!("the model found a time of {} us", point.offset_us))?;
            let beat = BeatLength::from_millis(point.ms_per_beat)
                .ok_or_else(|| format!("the model found a beat of {} ms", point.ms_per_beat))?;
            Ok(Section { start, beat, meter })
        })
        .collect()
}

/// Worker body downloading the missing tracker release binary and/or model weights.
fn run_download_worker(
    tracker: Tracker,
    assets: TimingAssets,
    release: Option<ReleaseAsset>,
    folder: &Path,
    weights: &Path,
    send: &Sender<Progress>,
    cancelled: &AtomicBool,
) {
    if cancelled.load(Ordering::Relaxed) || send.send(Progress::Downloaded(0.0)).is_err() {
        return;
    }
    let done = (|| -> Result<(), String> {
        let (bin_end, weights_start) = if assets == TimingAssets::Both {
            (0.2_f32, 0.2_f32)
        } else {
            (1.0_f32, 0.0_f32)
        };
        if let Some(asset) = release {
            let path = fetch_and_install_release(
                tracker,
                asset,
                folder,
                |share| {
                    !cancelled.load(Ordering::Relaxed)
                        && send
                            .send(Progress::Downloaded(share.clamp(0.0, 1.0) * bin_end))
                            .is_ok()
                },
                cancelled,
            )?;
            if !cancelled.load(Ordering::Relaxed) {
                drop(send.send(Progress::BinaryInstalled { tracker, path }));
            }
        }
        if matches!(assets, TimingAssets::Weights | TimingAssets::Both) {
            let span = 1.0 - weights_start;
            fetch(
                &source(tracker),
                weights,
                |share| {
                    !cancelled.load(Ordering::Relaxed)
                        && send
                            .send(Progress::Downloaded(
                                weights_start + share.clamp(0.0, 1.0) * span,
                            ))
                            .is_ok()
                },
                cancelled,
            )?;
        }
        Ok(())
    })();
    if !cancelled.load(Ordering::Relaxed) {
        drop(send.send(Progress::Ready(done)));
    }
}

/// Resolve the latest GitHub release archive URL and published SHA-256 from `SHA256SUMS.txt`.
fn resolve_release_download(
    spec: &ReleaseSpec,
    asset: ReleaseAsset,
) -> Result<(String, String), String> {
    const MAX_CHECKSUMS_BYTES: u64 = 64 * 1024;

    let cli = spec.cli_name;
    let redirect_agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .build()
        .new_agent();
    let latest_url = format!("https://github.com/{}/releases/latest", spec.repo);
    let latest = redirect_agent
        .head(&latest_url)
        .call()
        .map_err(|why| format!("finding the latest {cli} release: {}", chain(&why)))?;
    let location = latest
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| format!("github.com/{} returned no release redirect", spec.repo))?;
    let tag = parse_release_tag(spec.repo, location)?;

    let sums_url = format!(
        "https://github.com/{}/releases/download/{tag}/SHA256SUMS.txt",
        spec.repo
    );
    let mut sums_response = ureq::get(&sums_url)
        .call()
        .map_err(|why| format!("getting the {cli} checksums: {}", chain(&why)))?;
    let mut sums_body = String::new();
    let sums_size = sums_response
        .body_mut()
        .as_reader()
        .take(MAX_CHECKSUMS_BYTES.saturating_add(1))
        .read_to_string(&mut sums_body)
        .map_err(|why| format!("reading the {cli} checksums: {why}"))?;
    if u64::try_from(sums_size).unwrap_or(u64::MAX) > MAX_CHECKSUMS_BYTES {
        return Err(format!("the {cli} SHA256SUMS.txt response is too large"));
    }
    let (expected_sha256, filename) = parse_sha256sums_entry(&sums_body, asset.suffix, cli)?;
    let archive_url = format!(
        "https://github.com/{}/releases/download/{tag}/{filename}",
        spec.repo
    );
    Ok((archive_url, expected_sha256))
}

/// Download, verify against `SHA256SUMS.txt`, extract, validate with `--version`, and publish the
/// latest GitHub release executable for `tracker` into charter's data folder.
fn fetch_and_install_release(
    tracker: Tracker,
    asset: ReleaseAsset,
    folder: &Path,
    mut on_progress: impl FnMut(f32) -> bool,
    cancelled: &AtomicBool,
) -> Result<PathBuf, String> {
    const MAX_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024;

    let spec = release_spec(tracker);
    let cli = spec.cli_name;
    let binary_name = asset.binary_name(tracker);
    let directory = folder.join(cli);
    std::fs::create_dir_all(&directory).map_err(|why| format!("{}: {why}", directory.display()))?;
    let archive_name = match asset.archive {
        ArchiveKind::TarGz => "archive.tar.gz",
        ArchiveKind::Zip => "archive.zip",
    };
    let archive = crate::disk::partial_path(&directory.join(archive_name));
    let binary = directory.join(binary_name);
    let binary_partial = crate::disk::partial_path(&binary);

    let result = (|| {
        if cancelled.load(Ordering::Relaxed) {
            return Err(format!("{cli} download cancelled"));
        }
        let (archive_url, expected_sha256) = resolve_release_download(&spec, asset)?;
        if cancelled.load(Ordering::Relaxed) {
            return Err(format!("{cli} download cancelled"));
        }
        let mut response = ureq::get(&archive_url)
            .call()
            .map_err(|why| format!("getting the {cli} release archive: {}", chain(&why)))?;
        let body = response.body_mut();
        let length = body.content_length();
        if length.is_some_and(|length| length > MAX_ARCHIVE_BYTES) {
            return Err(format!("the {cli} archive is too large"));
        }
        let mut file = std::fs::File::create(&archive)
            .map_err(|why| format!("{}: {why}", archive.display()))?;
        copy_verified(
            &mut body.as_reader(),
            &mut file,
            &expected_sha256,
            length,
            MAX_ARCHIVE_BYTES,
            cli,
            || !cancelled.load(Ordering::Relaxed),
            |share| !cancelled.load(Ordering::Relaxed) && on_progress(share),
        )?;
        file.sync_all()
            .map_err(|why| format!("{}: {why}", archive.display()))?;
        drop(file);

        if cancelled.load(Ordering::Relaxed) {
            return Err(format!("{cli} download cancelled"));
        }
        let opened =
            std::fs::File::open(&archive).map_err(|why| format!("{}: {why}", archive.display()))?;
        let mut executable_file = std::fs::File::create(&binary_partial)
            .map_err(|why| format!("{}: {why}", binary_partial.display()))?;
        let slash_name = format!("/{binary_name}");
        let matches = |entry: &str| entry == binary_name || entry.ends_with(&slash_name);
        match asset.archive {
            ArchiveKind::TarGz => extract_tar_gz_binary(
                opened,
                &mut executable_file,
                matches,
                MAX_ARCHIVE_BYTES,
                binary_name,
                cli,
            )?,
            ArchiveKind::Zip => extract_zip_binary(
                opened,
                &mut executable_file,
                matches,
                MAX_ARCHIVE_BYTES,
                binary_name,
                cli,
            )?,
        }
        executable_file
            .sync_all()
            .map_err(|why| format!("{}: {why}", binary_partial.display()))?;
        drop(executable_file);

        set_executable(&binary_partial)?;
        if cancelled.load(Ordering::Relaxed) {
            return Err(format!("{cli} download cancelled"));
        }
        let backup = format!("{cli}.previous");
        activate_staged(
            &binary_partial,
            &binary,
            cli,
            |candidate| crate::binary::runs(candidate, "--version"),
            |partial, installed| {
                if cancelled.load(Ordering::Relaxed) {
                    return Err(format!("{cli} download cancelled"));
                }
                publish_binary(partial, installed, &backup, &directory, cli)
            },
        )?;
        Ok(binary)
    })();
    cleanup_partials(result, &archive, &binary_partial, |path| {
        std::fs::remove_file(path)
    })
}

/// Downloads `source`'s weights to `weights` through a partial file beside it, checking the
/// published SHA-256 before renaming and telling `on_progress` how far it has got.
fn fetch(
    source: &Source,
    weights: &Path,
    mut on_progress: impl FnMut(f32) -> bool,
    cancelled: &AtomicBool,
) -> Result<(), String> {
    if cancelled.load(Ordering::Relaxed) {
        return Err("beat tracker download cancelled".into());
    }
    let partial = crate::disk::partial_path(weights);
    if let Some(folder) = weights.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|why| format!("{}: {}", folder.display(), chain(&why)))?;
    }
    let downloaded = (|| {
        let mut response = ureq::get(source.url)
            .call()
            .map_err(|why| chain(&why).to_string())?;
        let body = response.body_mut();
        let length = body.content_length();
        let mut reader = body.as_reader();
        let mut file = std::fs::File::create(&partial)
            .map_err(|why| format!("{}: {}", partial.display(), chain(&why)))?;
        copy_weights_until(
            &mut reader,
            &mut file,
            length,
            source.sha256,
            &mut on_progress,
            cancelled,
        )
        .map_err(|why| format!("{}: {why}", partial.display()))?;
        file.sync_all()
            .map_err(|why| format!("{}: {}", partial.display(), chain(&why)))?;
        if cancelled.load(Ordering::Relaxed) {
            return Err("beat tracker download cancelled".into());
        }
        std::fs::rename(&partial, weights).map_err(|why| {
            format!(
                "{} to {}: {}",
                partial.display(),
                weights.display(),
                chain(&why)
            )
        })
    })();
    cleanup_partial_on_error(downloaded, &partial, |path| std::fs::remove_file(path))
}

/// Removes `partial` after a failed write-then-rename download.
fn cleanup_partial_on_error<T>(
    result: Result<T, String>,
    partial: &Path,
    remove: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<T, String> {
    if result.is_err() {
        drop(remove(partial));
    }
    result
}

/// Copies a response body, checking its SHA-256 and reporting the share received when known.
#[cfg(test)]
fn copy_weights(
    reader: &mut impl Read,
    file: &mut impl Write,
    length: Option<u64>,
    expected_sha256: &str,
    progress: &Sender<Progress>,
) -> Result<(), String> {
    copy_weights_until(
        reader,
        file,
        length,
        expected_sha256,
        |share| progress.send(Progress::Downloaded(share)).is_ok(),
        &AtomicBool::new(false),
    )
}

/// Copy a download until the finder cancels it, checking every read even without a length.
fn copy_weights_until(
    reader: &mut impl Read,
    file: &mut impl Write,
    length: Option<u64>,
    expected_sha256: &str,
    mut on_progress: impl FnMut(f32) -> bool,
    cancelled: &AtomicBool,
) -> Result<(), String> {
    let mut buffer = vec![0; 1 << 16];
    let (mut read, mut told) = (0_u64, 0_u64);
    let mut hash = Sha256::new();
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Err("beat tracker download cancelled".into());
        }
        let count = reader
            .read(&mut buffer)
            .map_err(|why| format!("reading the beat tracker: {}", chain(&why)))?;
        if count == 0 {
            break;
        }
        let chunk = buffer.get(..count).unwrap_or_default();
        file.write_all(chunk)
            .map_err(|why| format!("writing the beat tracker: {}", chain(&why)))?;
        hash.update(chunk);
        read = read.saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
        if let Some(length) = length.filter(|length| *length > 0)
            && read.saturating_mul(100).div_euclid(length) > told
        {
            told = read.saturating_mul(100).div_euclid(length);
            let share = download_share(read, length);
            if !on_progress(share) {
                return Err("beat tracker download cancelled".into());
            }
        }
    }
    if length.is_some_and(|length| length > 0 && read != length) {
        return Err("incomplete beat tracker download".into());
    }
    if sha256_hex(&hash.finalize()) != expected_sha256 {
        return Err("the download does not match the published weights".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn failure(answers: &[Answer]) -> Option<&str> {
        answers.iter().rev().find_map(|answer| {
            if let Answer::Timing {
                result: TimingJob::Refused { why } | TimingJob::Found(Err(why)),
                ..
            } = answer
            {
                Some(why.as_str())
            } else {
                None
            }
        })
    }

    fn job(tracker: Tracker) -> Job {
        Job {
            ticket: crate::test_support::ticket(),
            file: PathBuf::from("/songs/a.ogg"),
            decoded: None,
            ticks_per_beat: TicksPerBeat::default(),
            onsets: None,
            tracker,
            configured: String::new(),
        }
    }

    fn finding(ticket: Ticket, work: Receiver<Progress>) -> Finder {
        Finder {
            folder: None,
            beatthis: TrackerTool::default(),
            mapperatorinator: TrackerTool::default(),
            state: State::Finding {
                ticket,
                work,
                cancelled: Arc::default(),
                process: ChildHandle::default(),
            },
        }
    }

    fn downloading(job: Job, work: Receiver<Progress>) -> Finder {
        Finder {
            folder: None,
            beatthis: TrackerTool::default(),
            mapperatorinator: TrackerTool::default(),
            state: State::Downloading {
                job,
                assets: TimingAssets::Weights,
                work,
                cancelled: Arc::default(),
            },
        }
    }

    fn another_ticket() -> Ticket {
        let mut session = Session::default();
        session.update(charter_session::Action::InstallFfmpeg);
        let first = session.ffmpeg_ticket().unwrap();
        session.answer(Answer::Ffmpeg {
            ticket: first,
            result: InstallJob::Failed {
                why: "test request completed".into(),
            },
        });
        session.update(charter_session::Action::InstallFfmpeg);
        let next = session.ffmpeg_ticket().unwrap();
        assert_ne!(first, next);
        next
    }

    #[test]
    fn finder_uses_the_players_original_rate_without_reading_audio_again() {
        let source = Arc::new(Track::from_frames(22_050, vec![[0.25, -0.5]; 80]));
        let found = track_for(Path::new("/missing.wav"), Some(Arc::clone(&source)), |_| {
            panic!("must not re-read decoded audio")
        });
        assert!(found.is_ok());
        let found = found.unwrap();
        assert!(Arc::ptr_eq(&source, &found));
        assert_eq!(found.rate().get(), 22_050);
        assert_eq!(found.frames()[0], [0.25, -0.5]);
    }

    #[test]
    #[expect(
        clippy::little_endian_bytes,
        reason = "WAV fixture has little-endian fields"
    )]
    fn finder_decodes_audio_when_playback_has_not_loaded_it() {
        let mut wav = b"RIFF".to_vec();
        wav.extend_from_slice(&40_u32.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        for field in [1_u16, 2] {
            wav.extend_from_slice(&field.to_le_bytes());
        }
        wav.extend_from_slice(&8000_u32.to_le_bytes());
        wav.extend_from_slice(&32000_u32.to_le_bytes());
        for field in [4_u16, 16] {
            wav.extend_from_slice(&field.to_le_bytes());
        }
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&4_u32.to_le_bytes());
        wav.extend_from_slice(&[0, 0, 0, 0]);
        let found = track_for(Path::new("/missing.wav"), None, |_| Ok(wav));
        assert!(found.is_ok());
        assert_eq!(found.unwrap().rate().get(), 8000);
    }

    #[test]
    fn worker_progress_and_failure_are_emitted_in_order() {
        let (send, receive) = std::sync::mpsc::channel();
        let mut finder = finding(crate::test_support::ticket(), receive);
        send.send(Progress::Finding(0.5)).unwrap();
        let mut answers = Vec::new();
        assert!(finder.update(&mut answers));
        assert!(
            matches!(answers.as_slice(), [Answer::Timing { result: TimingJob::FindingProgress(share), .. }] if (*share - 0.5).abs() < f32::EPSILON)
        );
        send.send(Progress::Found(Err("too few beats".into())))
            .unwrap();
        assert!(!finder.update(&mut answers));
        assert!(
            matches!(answers.last(), Some(Answer::Timing { result: TimingJob::Found(Err(why)), .. }) if why == "too few beats")
        );
    }

    #[test]
    fn a_stopped_worker_drops_the_request_waiting_on_its_weights() {
        let mut answers = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();
        let mut finder = downloading(job(Tracker::BeatThis), receive);
        drop(send);

        assert!(!finder.update(&mut answers));
        assert!(matches!(finder.state, State::Idle));
        assert!(failure(&answers).unwrap().contains("timing finder stopped"));
    }

    #[test]
    fn cancelled_worker_is_drained_before_a_replacement_can_start() {
        let (search_send, search_receive) = std::sync::mpsc::channel();
        let mut finder = finding(crate::test_support::ticket(), search_receive);
        finder.cancel();
        assert!(
            matches!(&finder.state, State::Stopping { cancelled, .. } if cancelled.load(Ordering::Relaxed))
        );
        search_send.send(Progress::Finding(0.5)).unwrap();
        search_send
            .send(Progress::Found(Err("stale result".into())))
            .unwrap();
        assert!(matches!(finder.state, State::Stopping { .. }));
        let mut answers = Vec::new();
        finder.find(
            another_ticket(),
            PathBuf::from("/songs/b.ogg"),
            None,
            TicksPerBeat::default(),
            None,
            Tracker::BeatThis,
            String::new(),
            &mut answers,
        );
        assert!(failure(&answers).unwrap().contains("already running"));
        answers.clear();
        drop(search_send);
        assert!(!finder.update(&mut answers));
        assert!(matches!(finder.state, State::Idle));
        assert!(answers.is_empty());

        let (download_send, download_receive) = std::sync::mpsc::channel();
        finder.state = State::Downloading {
            job: job(Tracker::BeatThis),
            assets: TimingAssets::Weights,
            work: download_receive,
            cancelled: Arc::default(),
        };
        finder.cancel();
        download_send.send(Progress::Downloaded(0.5)).unwrap();
        drop(download_send);
        assert!(!finder.update(&mut answers));
        assert!(matches!(finder.state, State::Idle));
    }

    #[test]
    fn cancelling_twice_keeps_the_first_worker_until_it_exits() {
        let (send, receive) = std::sync::mpsc::channel();
        let mut finder = finding(crate::test_support::ticket(), receive);
        finder.cancel();
        finder.cancel();
        assert!(
            finder.ticket().is_some(),
            "stopping job still owns its ticket"
        );
        assert!(finder.update(&mut Vec::new()));
        send.send(Progress::Finding(0.5)).unwrap();
        drop(send);
        assert!(!finder.update(&mut Vec::new()));
    }

    #[test]
    fn a_download_failure_reports_its_cause_and_forgets_the_waiting_song() {
        let mut answers = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();
        let mut finder = downloading(job(Tracker::BeatThis), receive);
        send.send(Progress::Ready(Err("server refused the request".into())))
            .unwrap();

        assert!(!finder.update(&mut answers));
        assert!(matches!(finder.state, State::Idle));
        assert!(
            failure(&answers)
                .unwrap()
                .contains("the beat tracker did not download: server refused the request")
        );
        answers.clear();
        assert!(!finder.update(&mut answers));
        assert!(answers.is_empty());
    }

    #[test]
    fn a_second_download_is_refused_without_replacing_its_worker() {
        let mut answers = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();
        let mut finder = downloading(job(Tracker::BeatThis), receive);

        finder.download(another_ticket(), &mut answers);

        assert!(failure(&answers).unwrap().contains("already running"));
        send.send(Progress::Downloaded(0.5)).unwrap();
        assert!(finder.update(&mut answers));
        assert!(matches!(finder.state, State::Downloading { .. }));
    }

    #[test]
    fn a_cpu_run_without_a_waiting_job_is_refused() {
        let mut answers = Vec::new();
        let mut finder = Finder::default();

        finder.find_on_cpu(crate::test_support::ticket(), &mut answers);

        assert!(failure(&answers).unwrap().contains("CPU run"));
        answers.clear();
        assert!(!finder.update(&mut answers));
        assert!(answers.is_empty());
    }

    #[test]
    fn another_search_is_refused_while_a_worker_is_running() {
        let mut answers = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();
        let mut finder = finding(crate::test_support::ticket(), receive);

        finder.find(
            another_ticket(),
            PathBuf::from("/songs/b.ogg"),
            None,
            TicksPerBeat::default(),
            None,
            Tracker::BeatThis,
            String::new(),
            &mut answers,
        );

        assert!(failure(&answers).unwrap().contains("already running"));
        send.send(Progress::Found(Err("too few beats".into())))
            .unwrap();
        assert!(!finder.update(&mut answers));
        assert!(failure(&answers).unwrap().contains("too few beats"));
    }

    #[test]
    fn a_duplicate_live_ticket_does_not_revoke_its_existing_worker() {
        let ticket = crate::test_support::ticket();
        let (send, receive) = std::sync::mpsc::channel();
        let mut finder = finding(ticket, receive);
        let mut answers = Vec::new();
        finder.find(
            ticket,
            PathBuf::from("/songs/a.ogg"),
            None,
            TicksPerBeat::default(),
            None,
            Tracker::BeatThis,
            String::new(),
            &mut answers,
        );
        assert!(
            answers.is_empty(),
            "a duplicate must not terminate the active request"
        );
        assert_eq!(finder.ticket(), Some(ticket));
        send.send(Progress::Finding(0.5)).unwrap();
        assert!(finder.update(&mut answers));
        assert!(matches!(
            answers.as_slice(),
            [Answer::Timing {
                result: TimingJob::FindingProgress(_),
                ..
            }]
        ));
    }

    #[test]
    fn duplicate_download_or_cpu_request_does_not_revoke_a_live_worker() {
        let ticket = crate::test_support::ticket();
        let (send, receive) = std::sync::mpsc::channel();
        let mut finder = downloading(job(Tracker::BeatThis), receive);
        let mut answers = Vec::new();
        finder.download(ticket, &mut answers);
        finder.find_on_cpu(ticket, &mut answers);
        assert!(
            answers.is_empty(),
            "a duplicate must not terminate the active request"
        );
        send.send(Progress::Downloaded(0.5)).unwrap();
        assert!(finder.update(&mut answers));
        assert!(matches!(
            answers.as_slice(),
            [Answer::Timing {
                result: TimingJob::DownloadProgress(_),
                ..
            }]
        ));
    }

    #[test]
    fn a_refused_new_ticket_can_retry_after_the_old_worker_stops() {
        let first = crate::test_support::ticket();
        let second = another_ticket();
        let (send, receive) = std::sync::mpsc::channel();
        let mut finder = finding(first, receive);
        finder.cancel();
        let mut answers = Vec::new();
        finder.find(
            second,
            PathBuf::from("/songs/b.ogg"),
            None,
            TicksPerBeat::default(),
            None,
            Tracker::BeatThis,
            String::new(),
            &mut answers,
        );
        assert!(
            matches!(answers.as_slice(), [Answer::Timing { ticket, result: TimingJob::Refused { .. } }] if *ticket == second)
        );
        drop(send);
        assert!(!finder.update(&mut answers));
        answers.clear();
        finder.find(
            second,
            PathBuf::from("/songs/b.ogg"),
            None,
            TicksPerBeat::default(),
            None,
            Tracker::BeatThis,
            String::new(),
            &mut answers,
        );
        assert!(
            matches!(answers.as_slice(), [Answer::Timing { ticket, result: TimingJob::Found(Err(_)) }] if *ticket == second)
        );
    }

    #[test]
    fn no_graphics_card_asks_first_and_keeps_the_whole_job_for_the_cpu() {
        let mut answers = Vec::new();
        let decoded = Arc::new(Track::silence(22_050, 16));
        let (send, receive) = std::sync::mpsc::channel();
        let mut finder = finding(crate::test_support::ticket(), receive);
        let found = vec![Onset {
            seconds: 1.5,
            strength: 0.75,
        }];
        send.send(Progress::Finding(0.5)).unwrap();
        send.send(Progress::NoGpu(Job {
            ticket: crate::test_support::ticket(),
            file: PathBuf::from("/songs/a.ogg"),
            decoded: Some(Arc::clone(&decoded)),
            ticks_per_beat: TicksPerBeat::default(),
            onsets: Some(found.clone()),
            tracker: Tracker::Mapperatorinator,
            configured: String::new(),
        }))
        .unwrap();

        assert!(!finder.update(&mut answers));
        let State::NeedsCpu(job) = &finder.state else {
            panic!("the job should wait for the CPU");
        };
        assert_eq!(job.file, Path::new("/songs/a.ogg"));
        assert_eq!(job.tracker, Tracker::Mapperatorinator);
        assert!(
            job.decoded
                .as_ref()
                .is_some_and(|track| Arc::ptr_eq(track, &decoded))
        );
        // The onsets were measured before the graphics card was ruled out, so the CPU run must not
        // have to measure them again.
        assert_eq!(job.onsets.as_deref(), Some(found.as_slice()));
        assert!(failure(&answers).is_none());
        assert!(matches!(
            answers.last(),
            Some(Answer::Timing {
                result: TimingJob::GpuMissing,
                ..
            })
        ));
        finder.find_on_cpu(crate::test_support::ticket(), &mut answers);
        assert!(matches!(finder.state, State::Idle));
    }

    #[test]
    fn a_download_without_a_waiting_song_is_refused() {
        let mut answers = Vec::new();
        let mut finder = Finder::default();

        finder.download(crate::test_support::ticket(), &mut answers);

        assert!(failure(&answers).unwrap().contains("download"));
        assert!(matches!(finder.state, State::Idle));
        answers.clear();
        assert!(!finder.update(&mut answers));
        assert!(answers.is_empty());
    }

    #[test]
    fn progress_keeps_the_finder_active_until_the_worker_reports_a_result() {
        let mut answers = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();
        let mut finder = finding(crate::test_support::ticket(), receive);

        assert!(finder.update(&mut answers));
        send.send(Progress::Finding(0.42)).unwrap();
        assert!(finder.update(&mut answers));
        assert!(matches!(finder.state, State::Finding { .. }));
        send.send(Progress::Found(Err("too few beats".into())))
            .unwrap();
        assert!(!finder.update(&mut answers));
        assert!(matches!(finder.state, State::Idle));
        assert!(failure(&answers).unwrap().contains("too few beats"));
    }

    #[test]
    fn found_timing_is_emitted_for_the_views_review() {
        let mut answers = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();
        let mut finder = finding(crate::test_support::ticket(), receive);
        let timing = Timing {
            anchors: vec![charter_document::Anchor {
                tick: charter_document::Tick::new(0),
                seconds: charter_document::Origin::try_from(3.0).unwrap(),
            }],
            tempo: charter_document::Bpm::try_from(132.0).unwrap(),
            events: vec![],
        };
        send.send(Progress::Found(Ok(timing.clone()))).unwrap();

        assert!(!finder.update(&mut answers));
        assert!(matches!(finder.state, State::Idle));
        assert!(
            matches!(answers.as_slice(), [Answer::Timing { result: TimingJob::Found(Ok(found)), .. }] if found == &timing)
        );
        assert_eq!(failure(&answers), None);
    }

    #[test]
    fn copying_weights_reports_each_crossed_percentage_and_preserves_the_bytes() {
        let bytes = vec![7; 2 * (1 << 16)];
        let expected = "51b1754edc87242e9dd3190af0d6bbc796d258fd14cc6bac980cded045b19824";
        let mut output = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();

        copy_weights(
            &mut Cursor::new(&bytes),
            &mut output,
            Some(u64::try_from(bytes.len()).unwrap()),
            expected,
            &send,
        )
        .unwrap();

        assert_eq!(output, bytes);
        let reports: Vec<_> = receive.try_iter().collect();
        assert!(matches!(reports.first(), Some(Progress::Downloaded(0.5))));
        assert!(matches!(reports.get(1), Some(Progress::Downloaded(1.0))));
        assert_eq!(reports.len(), 2);
    }

    #[test]
    fn a_weight_stream_without_a_known_positive_length_sends_no_percentages() {
        let expected = "9a129038d9a00aed0cf6a7ea059ca50a813449061ab87848cf1a13eafdf33b2c";
        for length in [None, Some(0)] {
            let mut output = Vec::new();
            let (send, receive) = std::sync::mpsc::channel();
            copy_weights(
                &mut Cursor::new(b"weights"),
                &mut output,
                length,
                expected,
                &send,
            )
            .unwrap();
            assert_eq!(output, b"weights");
            assert!(receive.try_recv().is_err());
        }
    }

    #[test]
    fn a_weight_stream_matching_its_expected_hash_is_accepted() {
        let expected = "9a129038d9a00aed0cf6a7ea059ca50a813449061ab87848cf1a13eafdf33b2c";
        let mut output = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();

        copy_weights(
            &mut Cursor::new(b"weights"),
            &mut output,
            Some(7),
            expected,
            &send,
        )
        .unwrap();

        assert_eq!(output, b"weights");
        drop(receive);
    }

    #[test]
    fn a_weight_stream_with_the_wrong_hash_is_refused_even_when_its_length_matches() {
        let expected = "9a129038d9a00aed0cf6a7ea059ca50a813449061ab87848cf1a13eafdf33b2c";
        let mut output = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();

        let error = copy_weights(
            &mut Cursor::new(b"weightz"),
            &mut output,
            Some(7),
            expected,
            &send,
        )
        .unwrap_err();

        assert!(error.contains("does not match the published weights"));
        assert_eq!(output, b"weightz");
        drop(receive);
    }

    #[test]
    fn a_short_weight_response_is_not_accepted_as_a_complete_checkpoint() {
        let mut output = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();

        let expected = "9834a14ab9bcaa0f6a8da71073617eac8f004e596a3fa11d807b84631b825d9d";
        let error = copy_weights(
            &mut Cursor::new(b"partial"),
            &mut output,
            Some(10),
            expected,
            &send,
        )
        .unwrap_err();

        assert!(error.contains("incomplete"));
        assert_eq!(output, b"partial");
        drop(receive);
    }

    #[test]
    fn a_failed_weight_write_reports_the_error_without_claiming_a_complete_download() {
        struct FailingWriter;
        #[expect(
            clippy::missing_trait_methods,
            reason = "a failing test writer; the standard provided methods are right"
        )]
        impl Write for FailingWriter {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::Error::other("out of space"))
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let (send, receive) = std::sync::mpsc::channel();
        let expected = "9a129038d9a00aed0cf6a7ea059ca50a813449061ab87848cf1a13eafdf33b2c";
        let error = copy_weights(
            &mut Cursor::new(b"weights"),
            &mut FailingWriter,
            Some(7),
            expected,
            &send,
        )
        .unwrap_err();
        assert!(error.contains("writing the beat tracker"));
        assert!(error.contains("out of space"));
        assert!(receive.try_recv().is_err());
    }

    #[test]
    fn a_failed_weight_read_preserves_the_error_without_claiming_a_complete_download() {
        struct FailingReader;
        #[expect(
            clippy::missing_trait_methods,
            reason = "a failing test reader; the standard provided methods are right"
        )]
        impl Read for FailingReader {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("stream broke"))
            }
        }
        let (send, receive) = std::sync::mpsc::channel();
        let mut output = Vec::new();
        let expected = "9a129038d9a00aed0cf6a7ea059ca50a813449061ab87848cf1a13eafdf33b2c";
        let error =
            copy_weights(&mut FailingReader, &mut output, Some(7), expected, &send).unwrap_err();
        assert!(error.contains("reading the beat tracker"));
        assert!(error.contains("stream broke"));
        assert!(output.is_empty());
        assert!(receive.try_recv().is_err());
    }

    #[test]
    fn without_a_data_folder_the_host_hears_why_nothing_was_found() {
        let mut answers = Vec::new();
        let mut finder = Finder::new(None);
        finder.find(
            crate::test_support::ticket(),
            PathBuf::from("/songs/a.ogg"),
            None,
            TicksPerBeat::default(),
            None,
            Tracker::Mapperatorinator,
            String::new(),
            &mut answers,
        );
        assert!(
            failure(&answers).is_some_and(|message| message.contains("no data folder")),
            "{:?}",
            failure(&answers)
        );
        assert!(matches!(finder.state, State::Idle));
        answers.clear();
        assert!(!finder.update(&mut answers));
        assert!(answers.is_empty());
    }

    #[test]
    fn release_assets_cover_linux_macos_arm64_and_windows_x86_64() {
        let linux = release_asset(Platform::Linux, "x86_64").unwrap();
        assert_eq!(linux.suffix, "-linux-x86_64.tar.gz");
        assert_eq!(linux.archive, ArchiveKind::TarGz);
        assert_eq!(linux.binary_name(Tracker::BeatThis), "beatthis-cli");
        assert_eq!(
            linux.binary_name(Tracker::Mapperatorinator),
            "timingator-cli"
        );

        let mac = release_asset(Platform::MacOs, "aarch64").unwrap();
        assert_eq!(mac.suffix, "-macos-aarch64.tar.gz");
        assert_eq!(mac.archive, ArchiveKind::TarGz);

        let win = release_asset(Platform::Windows, "x86_64").unwrap();
        assert_eq!(win.suffix, "-windows-x86_64.zip");
        assert_eq!(win.archive, ArchiveKind::Zip);
        assert_eq!(win.binary_name(Tracker::BeatThis), "beatthis-cli.exe");
        assert_eq!(
            win.binary_name(Tracker::Mapperatorinator),
            "timingator-cli.exe"
        );

        assert!(release_asset(Platform::Linux, "aarch64").is_none());
        assert!(release_asset(Platform::MacOs, "x86_64").is_none());
        assert!(release_asset(Platform::Other, "x86_64").is_none());
    }

    #[test]
    fn tracker_help_offers_download_on_supported_platforms_and_manual_instructions_elsewhere() {
        for (tracker, repo) in [
            (Tracker::BeatThis, "github.com/cN3rd/beatthis-cli"),
            (Tracker::Mapperatorinator, "github.com/cN3rd/timingator-cli"),
        ] {
            let linux = tracker_help(tracker, Platform::Linux, "x86_64");
            assert!(linux.downloadable);
            assert!(linux.text.contains(repo));
            let mac = tracker_help(tracker, Platform::MacOs, "aarch64");
            assert!(mac.downloadable);
            let win = tracker_help(tracker, Platform::Windows, "x86_64");
            assert!(win.downloadable);

            let unsupported = tracker_help(tracker, Platform::Linux, "aarch64");
            assert!(!unsupported.downloadable);
            assert!(unsupported.text.contains(repo));
        }
    }

    #[test]
    fn missing_tracker_binary_offers_download_on_supported_platforms_and_fails_elsewhere() {
        let mut answers = Vec::new();
        let mut finder = Finder::new(Some(PathBuf::from("/nonexistent-charter-data")));
        finder.beatthis.probe.set_checked(None);
        finder.start_on(
            job(Tracker::BeatThis),
            false,
            Platform::Linux,
            "x86_64",
            &mut answers,
        );
        assert!(matches!(
            answers.as_slice(),
            [Answer::Timing {
                result: TimingJob::DownloadNeeded(TimingAssets::Both),
                ..
            }]
        ));
        assert!(matches!(
            finder.state,
            State::NeedsDownload {
                assets: TimingAssets::Both,
                ..
            }
        ));

        answers.clear();
        finder.state = State::Idle;
        finder.start_on(
            job(Tracker::BeatThis),
            false,
            Platform::Linux,
            "aarch64",
            &mut answers,
        );
        assert!(
            failure(&answers).is_some_and(|message| message.contains("beatthis-cli")),
            "{answers:?}"
        );
        assert!(matches!(finder.state, State::Idle));
    }

    #[test]
    fn binary_installed_during_timing_download_updates_job_path_and_notifies_session() {
        let (send, receive) = std::sync::mpsc::channel();
        let mut finder = Finder {
            folder: Some(PathBuf::from("/data")),
            beatthis: TrackerTool::default(),
            mapperatorinator: TrackerTool::default(),
            state: State::Downloading {
                job: job(Tracker::BeatThis),
                assets: TimingAssets::Both,
                work: receive,
                cancelled: Arc::default(),
            },
        };
        send.send(Progress::BinaryInstalled {
            tracker: Tracker::BeatThis,
            path: PathBuf::from("/data/beatthis-cli/beatthis-cli"),
        })
        .unwrap();
        let mut answers = Vec::new();
        assert!(finder.update(&mut answers));
        assert!(matches!(
            answers.as_slice(),
            [Answer::UsedTrackerPath {
                tracker: Tracker::BeatThis,
                path,
            }] if path == Path::new("/data/beatthis-cli/beatthis-cli")
        ));
        let State::Downloading { job, .. } = &finder.state else {
            panic!("should remain downloading weights after binary installs");
        };
        assert_eq!(job.configured, "/data/beatthis-cli/beatthis-cli");
    }

    #[test]
    fn settings_tracker_install_emits_progress_and_cancels_when_probe_finds_a_binary() {
        let (probe_send, probe_receive) = std::sync::mpsc::channel();
        let (install_send, install_receive) = std::sync::mpsc::channel();
        let mut finder = Finder::new(Some(PathBuf::from("/data")));
        finder.beatthis.probe = Probe::Checking {
            configured: "/tools/beatthis-cli".into(),
            work: probe_receive,
        };
        finder.beatthis.install = Install::Running {
            ticket: crate::test_support::ticket(),
            work: install_receive,
            cancelled: Arc::default(),
        };
        install_send.send(InstallProgress::Downloaded(0.5)).unwrap();
        let mut answers = Vec::new();
        assert!(finder.update(&mut answers));
        assert!(matches!(
            answers.as_slice(),
            [Answer::TrackerInstall {
                tracker: Tracker::BeatThis,
                result: InstallJob::Progress(share),
                ..
            }] if (*share - 0.5).abs() < f32::EPSILON
        ));
        answers.clear();

        probe_send.send(Some("/tools/beatthis-cli".into())).unwrap();
        assert!(finder.update(&mut answers));
        assert!(matches!(
            answers.as_slice(),
            [Answer::TrackerFound {
                tracker: Tracker::BeatThis,
                binary: Some(path),
            }] if path == Path::new("/tools/beatthis-cli")
        ));
        assert!(matches!(finder.beatthis.install, Install::Stopping { .. }));
        drop(install_send);
        assert!(!finder.update(&mut answers));
        assert!(matches!(finder.beatthis.install, Install::Idle));
    }

    #[test]
    fn tracker_commands_pass_weights_stdin_audio_device_and_progress_flags() {
        let bt = beatthis_command(
            Path::new("/tools/beatthis-cli"),
            Path::new("/data/beat_this-final0.ckpt"),
        );
        let bt_args: Vec<_> = bt
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            bt_args,
            ["--weights", "/data/beat_this-final0.ckpt", "--audio", "-"]
        );

        let gpu = mapperatorinator_command(
            Path::new("/tools/timingator-cli"),
            Path::new("/data/timingator-v32-f16.gguf"),
            false,
        );
        let gpu_args: Vec<_> = gpu
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            gpu_args,
            [
                "--weights",
                "/data/timingator-v32-f16.gguf",
                "--audio",
                "-",
                "--device",
                "gpu",
                "--progress",
            ]
        );

        let cpu = mapperatorinator_command(
            Path::new("/tools/timingator-cli"),
            Path::new("/data/timingator-v32-f16.gguf"),
            true,
        );
        let cpu_args: Vec<_> = cpu
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(cpu_args[5], "cpu");
    }

    #[test]
    #[expect(
        clippy::little_endian_bytes,
        reason = "verifies little-endian RIFF/WAVE header and IEEE float samples"
    )]
    fn wav_encoder_writes_valid_mono_float32_wave_header_and_samples() {
        let samples = [0.25_f32, -0.5, 1.0];
        let mut bytes = Vec::new();
        write_wav_f32(&mut bytes, 16_000, &samples).unwrap();
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(&bytes[12..16], b"fmt ");
        assert_eq!(u16::from_le_bytes([bytes[20], bytes[21]]), 3);
        assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 1);
        assert_eq!(
            u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]),
            16_000
        );
        assert_eq!(&bytes[36..40], b"data");
        assert_eq!(
            u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]),
            12
        );
        let decoded: Vec<f32> = bytes[44..]
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(f32::from_le_bytes)
            .collect();
        assert_eq!(decoded, samples);
    }

    #[test]
    fn parse_beatthis_output_reads_json_and_rejects_empty_or_malformed_text() {
        let parsed = parse_beatthis_output("{\"beats\":[0.5,1.0],\"downbeats\":[0.5]}\n").unwrap();
        assert_eq!(
            parsed,
            BeatsResponse {
                beats: vec![0.5, 1.0],
                downbeats: vec![0.5],
            }
        );
        parse_beatthis_output("   ").unwrap_err();
        parse_beatthis_output("not json").unwrap_err();
    }

    #[test]
    fn mapperatorinator_stream_reports_progress_points_no_gpu_and_cancellation() {
        let stream = concat!(
            "{\"progress\":{\"done\":8,\"total\":16}}\n",
            "{\"progress\":{\"done\":16,\"total\":16}}\n",
            "{\"points\":[{\"offset_us\":4000,\"ms_per_beat\":500.0,\"meter\":4}]}\n"
        );
        let mut progress = Vec::new();
        let parsed = read_mapperatorinator_stream(Cursor::new(stream), |share| {
            progress.push(share);
            true
        })
        .unwrap();
        assert_eq!(progress, [0.5, 1.0]);
        assert_eq!(
            parsed,
            MapperStream::Points(vec![TimingPointWire {
                offset_us: 4000,
                ms_per_beat: 500.0,
                meter: 4,
            }])
        );

        let no_gpu =
            read_mapperatorinator_stream(Cursor::new("{\"no_gpu\":true}\n"), |_| true).unwrap();
        assert_eq!(no_gpu, MapperStream::NoGpu);

        let cancelled = read_mapperatorinator_stream(Cursor::new(stream), |_| false).unwrap();
        assert_eq!(cancelled, MapperStream::Cancelled);
    }

    #[test]
    fn bounded_stderr_caps_kept_bytes_while_draining_the_rest() {
        let huge = vec![b'x'; 128 * 1024];
        let mut cursor = Cursor::new(huge);
        let kept = read_bounded_stderr(&mut cursor);
        assert_eq!(u64::try_from(kept.len()).unwrap(), MAX_STDERR_BYTES);
        assert_eq!(cursor.position(), 128 * 1024);
    }

    #[test]
    fn the_models_timing_points_become_sections_and_a_bar_of_no_beats_is_refused() {
        let point = |offset_us, ms_per_beat, meter| TimingPointWire {
            offset_us,
            ms_per_beat,
            meter,
        };
        let found = sections(&[point(4_000, 600.0, 4), point(2_382_000, 300.0, 7)]).unwrap();
        assert_eq!(found.len(), 2);
        assert!((found[0].start.seconds() - 0.004).abs() < 1e-12);
        assert!((found[1].beat.seconds() - 0.3).abs() < 1e-12);
        assert_eq!(found[1].meter.get(), 7);
        for meter in [0, -1, 70_000] {
            sections(&[point(0, 500.0, meter)]).unwrap_err();
        }
    }

    #[test]
    fn the_models_invalid_beat_lengths_are_refused() {
        for ms_per_beat in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::from_bits(1)] {
            let error = sections(&[TimingPointWire {
                offset_us: 0,
                ms_per_beat,
                meter: 4,
            }])
            .unwrap_err();
            assert!(error.contains("beat"), "{ms_per_beat}: {error}");
        }
    }

    #[test]
    fn each_model_keeps_its_own_weights_in_the_data_folder() {
        let finder = Finder::new(Some(PathBuf::from("/data")));
        let mut answers = Vec::new();
        assert_eq!(
            finder.weights(
                crate::test_support::ticket(),
                Tracker::BeatThis,
                &mut answers
            ),
            Some(PathBuf::from("/data/beat_this-final0.ckpt"))
        );
        assert_eq!(
            finder.weights(
                crate::test_support::ticket(),
                Tracker::Mapperatorinator,
                &mut answers
            ),
            Some(PathBuf::from("/data/timingator-v32-f16.gguf"))
        );
        assert!(answers.is_empty());
        assert!(
            source(Tracker::Mapperatorinator)
                .url
                .starts_with("https://huggingface.co/")
        );
    }

    #[test]
    fn a_failed_weight_download_removes_its_partial_file() {
        let mut removed = None;
        let result = cleanup_partial_on_error(
            Err::<(), _>("stream broke".to_owned()),
            Path::new("/data/beat_this-final0.ckpt.partial"),
            |path| {
                removed = Some(path.to_path_buf());
                Ok(())
            },
        );

        assert_eq!(result, Err("stream broke".to_owned()));
        assert_eq!(
            removed.as_deref(),
            Some(Path::new("/data/beat_this-final0.ckpt.partial"))
        );
    }
}
