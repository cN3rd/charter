//! Finding a song's timing from its audio, off the window's thread: the model's weights
//! downloaded once the user agrees, then either Beat This!'s beats with a tempo map fitted to
//! them, or Mapperatorinator's timing points.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};

use charter_audio::{Onset, Track};
use charter_document::Timing;
use charter_document::{BeatLength, ResolvedTime, Section, TicksPerBeat};
use charter_session::{Answer, Ticket, TimingJob, Tracker};
use sha2::{Digest, Sha256};

use crate::report::chain;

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
}

/// The one timing job pending or running in the finder.
#[derive(Default)]
enum State {
    /// No job is pending or running.
    #[default]
    Idle,
    /// Waiting for permission to download weights.
    NeedsWeights(Job),
    /// Downloading weights for the job.
    Downloading {
        /// Job to start after the weights are stored.
        job: Job,
        /// Progress and result from the download worker.
        work: Receiver<Progress>,
        /// Cancellation of this worker.
        cancelled: Arc<AtomicBool>,
    },
    /// Waiting for permission to run on the CPU.
    NeedsCpu(Job),
    /// Finding the timing on a worker.
    Finding {
        /// Identity of the active request.
        ticket: Ticket,
        /// Progress and result of the search.
        work: Receiver<Progress>,
        /// Cancellation flag checked between model kernels.
        cancelled: Arc<AtomicBool>,
    },
    /// Cancelled work still owns the worker until it disconnects.
    Stopping {
        /// Identity retained until the cancelled worker exits.
        ticket: Ticket,
        /// Worker channel retained to prevent overlap.
        work: Receiver<Progress>,
        /// The cancelled worker's own flag.
        cancelled: Arc<AtomicBool>,
    },
}

/// What a thread of the finder has to say.
enum Progress {
    /// This share of the weights has downloaded.
    Downloaded(f32),
    /// The weights are in place, or why they are not.
    Weights(Result<(), String>),
    /// Finding the timing is this share of the way done.
    Finding(f32),
    /// There is no graphics card to run this job on, so it waits for the user to allow the CPU.
    NoGpu(Job),
    /// The timing found, or why none was.
    Found(Result<Timing, String>),
}

/// Finds timing when the session asks, a job at a time.
#[derive(Default)]
pub(crate) struct Finder {
    /// The data folder the weights are kept in, when the user's is known.
    folder: Option<PathBuf>,
    /// The current timing job, if any.
    state: State,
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
    /// Identity of the pending or running job.
    pub(crate) const fn ticket(&self) -> Option<Ticket> {
        match &self.state {
            State::Idle => None,
            State::NeedsWeights(job) | State::NeedsCpu(job) | State::Downloading { job, .. } => {
                Some(job.ticket)
            }
            State::Finding { ticket, .. } | State::Stopping { ticket, .. } => Some(*ticket),
        }
    }

    /// Ask the worker to stop and retain it until it exits; kernels already running must finish.
    pub(crate) fn cancel(&mut self) {
        match std::mem::take(&mut self.state) {
            State::Finding {
                ticket,
                work,
                cancelled,
            }
            | State::Downloading {
                job: Job { ticket, .. },
                work,
                cancelled,
            }
            | State::Stopping {
                ticket,
                work,
                cancelled,
            } => {
                cancelled.store(true, Ordering::Relaxed);
                self.state = State::Stopping {
                    ticket,
                    work,
                    cancelled,
                };
            }
            State::Idle | State::NeedsWeights(_) | State::NeedsCpu(_) => {}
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

    /// A finder keeping the weights in `folder`.
    pub(crate) fn new(folder: Option<PathBuf>) -> Self {
        Self {
            folder,
            ..Self::default()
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
        reason = "the host supplies the decoded track alongside the existing request parameters"
    )]
    pub(crate) fn find(
        &mut self,
        ticket: Ticket,
        file: PathBuf,
        decoded: Option<Arc<Track>>,
        ticks_per_beat: TicksPerBeat,
        onsets: Option<Vec<Onset>>,
        tracker: Tracker,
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
            | State::NeedsWeights(_)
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
    /// graphics card when its model wants one, or asks the host to let the weights download
    /// first.
    fn start(&mut self, job: Job, on_cpu: bool, answers: &mut Vec<Answer>) {
        let Job {
            ticket,
            file,
            decoded,
            ticks_per_beat,
            onsets,
            tracker,
        } = job;
        let Some(weights) = self.weights(ticket, tracker, answers) else {
            return;
        };
        if !weights.exists() {
            self.state = State::NeedsWeights(Job {
                ticket,
                file,
                decoded,
                ticks_per_beat,
                onsets,
                tracker,
            });
            answers.push(Answer::Timing {
                ticket,
                result: TimingJob::WeightsNeeded,
            });
            return;
        }
        let (send, receive) = std::sync::mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        std::thread::spawn(move || {
            use charter_mapperatorinator_burn::Device;

            if worker_cancelled.load(Ordering::Relaxed)
                || send.send(Progress::Finding(0.0)).is_err()
            {
                return;
            }
            let tell = |share| {
                !worker_cancelled.load(Ordering::Relaxed)
                    && send.send(Progress::Finding(share)).is_ok()
            };
            let found = match tracker {
                Tracker::BeatThis => timing_of(
                    &file,
                    decoded.as_ref(),
                    &weights,
                    ticks_per_beat,
                    onsets,
                    &worker_cancelled,
                ),
                Tracker::Mapperatorinator if on_cpu => mapperatorinator(
                    &file,
                    decoded.as_ref(),
                    &weights,
                    ticks_per_beat,
                    Device::Cpu,
                    tell,
                    &worker_cancelled,
                ),
                Tracker::Mapperatorinator if gpu() => mapperatorinator(
                    &file,
                    decoded.as_ref(),
                    &weights,
                    ticks_per_beat,
                    Device::Gpu,
                    tell,
                    &worker_cancelled,
                ),
                Tracker::Mapperatorinator => {
                    if !worker_cancelled.load(Ordering::Relaxed) {
                        drop(send.send(Progress::NoGpu(Job {
                            ticket,
                            file,
                            decoded,
                            ticks_per_beat,
                            onsets,
                            tracker,
                        })));
                    }
                    return;
                }
            };
            if !worker_cancelled.load(Ordering::Relaxed) {
                drop(send.send(Progress::Found(found)));
            }
        });
        self.state = State::Finding {
            ticket,
            work: receive,
            cancelled,
        };
    }

    /// Downloads the waiting song's model's weights, the user having agreed, then finds its
    /// timing.
    pub(crate) fn download(&mut self, ticket: Ticket, answers: &mut Vec<Answer>) {
        self.reap_stopping();
        if self.ticket() == Some(ticket) && !matches!(self.state, State::NeedsWeights(_)) {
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
        let job = match std::mem::take(&mut self.state) {
            State::NeedsWeights(job) if job.ticket == ticket => job,
            State::NeedsWeights(job) => {
                self.state = State::NeedsWeights(job);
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
        let Some(weights) = self.weights(job.ticket, tracker, answers) else {
            self.state = State::NeedsWeights(job);
            return;
        };
        let (send, receive) = std::sync::mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        std::thread::spawn(move || {
            if worker_cancelled.load(Ordering::Relaxed)
                || send.send(Progress::Downloaded(0.0)).is_err()
            {
                return;
            }
            let done = fetch(&source(tracker), &weights, &send, &worker_cancelled);
            if !worker_cancelled.load(Ordering::Relaxed) {
                drop(send.send(Progress::Weights(done)));
            }
        });
        self.state = State::Downloading {
            job,
            work: receive,
            cancelled,
        };
    }

    /// Passes on what the finder's thread has to say. Says whether it is still at work, so the
    /// window keeps drawing its progress.
    pub(crate) fn update(&mut self, answers: &mut Vec<Answer>) -> bool {
        self.reap_stopping();
        if matches!(self.state, State::Stopping { .. }) {
            return true;
        }
        let (ticket, work) = match &self.state {
            State::Downloading { job, work, .. } => (job.ticket, work),
            State::Finding { ticket, work, .. } => (*ticket, work),
            State::Idle | State::NeedsWeights(_) | State::NeedsCpu(_) | State::Stopping { .. } => {
                return false;
            }
        };
        loop {
            match work.try_recv() {
                Ok(Progress::Downloaded(share)) => answers.push(Answer::Timing {
                    ticket,
                    result: TimingJob::WeightsProgress(share),
                }),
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
                    return false;
                }
                Ok(Progress::Weights(Ok(()))) => {
                    if let State::Downloading { job, .. } = std::mem::take(&mut self.state) {
                        self.start(job, false, answers);
                    }
                    return true;
                }
                Ok(Progress::Weights(Err(why))) => {
                    self.state = State::Idle;
                    answers.push(Answer::Timing {
                        ticket,
                        result: TimingJob::Found(Err(format!(
                            "the beat tracker did not download: {why}"
                        ))),
                    });
                    return false;
                }
                Ok(Progress::Found(found)) => {
                    self.state = State::Idle;
                    answers.push(Answer::Timing {
                        ticket,
                        result: TimingJob::Found(found),
                    });
                    return false;
                }
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => {
                    self.state = State::Idle;
                    answers.push(Answer::Timing {
                        ticket,
                        result: TimingJob::Found(Err("the timing finder stopped".into())),
                    });
                    return false;
                }
            }
        }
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

/// The timing of the audio in `file`: its beats from the tracker with the weights at `weights`,
/// and a tempo map fitted to them and to `onsets`, or the audio's own when they are not given.
fn timing_of(
    file: &Path,
    decoded: Option<&Arc<Track>>,
    weights: &Path,
    ticks_per_beat: TicksPerBeat,
    onsets: Option<Vec<Onset>>,
    cancelled: &AtomicBool,
) -> Result<Timing, String> {
    // ponytail: the tracker reads its weights by path and a song's audio is read once here, so
    // the finder goes to the file system directly rather than through the host's Disk.
    if cancelled.load(Ordering::Relaxed) {
        return Err("timing search cancelled".into());
    }
    let track = track_for(file, decoded.cloned(), |path| std::fs::read(path))?;
    let mono = track.to_mono();
    let tracker = charter_beatthis_burn::Tracker::from_checkpoint(weights)
        .map_err(|why| format!("{}: {}", weights.display(), chain(&why)))?;
    if cancelled.load(Ordering::Relaxed) {
        return Err("timing search cancelled".into());
    }
    let beats = tracker
        .track(&mono)
        .map_err(|why| chain(&why).to_string())?;
    if cancelled.load(Ordering::Relaxed) {
        return Err("timing search cancelled".into());
    }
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

/// Whether there is a graphics card to run Mapperatorinator's model on. Asked once, since asking
/// sets the device up.
fn gpu() -> bool {
    static GPU: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *GPU.get_or_init(charter_mapperatorinator_burn::graphics_card)
}

/// The timing of the audio in `file` as Mapperatorinator's timing model, with the weights at
/// `weights`, finds it on `device`, telling `progress` the share of the way it has got.
fn mapperatorinator(
    file: &Path,
    decoded: Option<&Arc<Track>>,
    weights: &Path,
    ticks_per_beat: TicksPerBeat,
    device: charter_mapperatorinator_burn::Device,
    mut progress: impl FnMut(f32) -> bool,
    cancelled: &AtomicBool,
) -> Result<Timing, String> {
    if cancelled.load(Ordering::Relaxed) {
        return Err("timing search cancelled".into());
    }
    let track = track_for(file, decoded.cloned(), |path| std::fs::read(path))?;
    let mono = track.to_mono();
    let model =
        std::fs::read(weights).map_err(|why| format!("{}: {}", weights.display(), chain(&why)))?;
    let timer = charter_mapperatorinator_burn::Timer::load(&model, device)
        .map_err(|why| format!("{}: {why:#}", weights.display()))?;
    if cancelled.load(Ordering::Relaxed) {
        return Err("timing search cancelled".into());
    }
    let count = |windows: usize| u64::try_from(windows).unwrap_or(u64::MAX);
    let points = timer
        .run(&mono, |done, all| {
            if !cancelled.load(Ordering::Relaxed) {
                let _: bool = progress(download_share(count(done), count(all)));
            }
        })
        .map_err(|why| format!("{why:#}"))?;
    if cancelled.load(Ordering::Relaxed) {
        return Err("timing search cancelled".into());
    }
    let sections = sections(&points)?;
    charter_document::sectioned(&sections, ticks_per_beat)
        .map(|made| made.timing)
        .map_err(|why| match why {
            charter_document::SectionError::Empty => {
                "the model found no timing in the audio".to_owned()
            }
            charter_document::SectionError::OutOfRange(_) => why.to_string(),
        })
}

/// Mapperatorinator's osu! timing points as the sections of a tempo map.
fn sections(points: &[charter_mapperatorinator_burn::TimingPoint]) -> Result<Vec<Section>, String> {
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

/// Downloads `source`'s weights to `weights` through a partial file beside it, checking the
/// published SHA-256 before renaming and telling `progress` how far it has got.
fn fetch(
    source: &Source,
    weights: &Path,
    progress: &Sender<Progress>,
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
            progress,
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
        progress,
        &AtomicBool::new(false),
    )
}

/// Copy a download until the finder cancels it, checking every read even without a length.
fn copy_weights_until(
    reader: &mut impl Read,
    file: &mut impl Write,
    length: Option<u64>,
    expected_sha256: &str,
    progress: &Sender<Progress>,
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
            if progress.send(Progress::Downloaded(share)).is_err() {
                return Err("beat tracker download cancelled".into());
            }
        }
    }
    if length.is_some_and(|length| length > 0 && read != length) {
        return Err("incomplete beat tracker download".into());
    }
    if format!("{:x}", hash.finalize()) != expected_sha256 {
        return Err("the download does not match the published weights".into());
    }
    Ok(())
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "download progress is approximate"
)]
/// Approximate fraction of `length` that `read` is, from 0 to 1: of the weights downloaded, or
/// of the windows decoded.
fn download_share(read: u64, length: u64) -> f32 {
    read as f32 / length as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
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
        }
    }

    fn another_ticket() -> Ticket {
        let mut session = charter_session::Session::default();
        session.update(charter_session::Action::InstallFfmpeg);
        let first = session.ffmpeg_ticket().unwrap();
        session.answer(Answer::Ffmpeg {
            ticket: first,
            result: charter_session::FfmpegJob::Failed {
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
        let mut finder = Finder {
            state: State::Finding {
                ticket: crate::test_support::ticket(),
                work: receive,
                cancelled: Arc::default(),
            },
            ..Finder::default()
        };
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
        let mut finder = Finder {
            state: State::Downloading {
                job: job(Tracker::BeatThis),
                work: receive,
                cancelled: Arc::default(),
            },
            ..Finder::default()
        };
        drop(send);

        assert!(!finder.update(&mut answers));
        assert!(matches!(finder.state, State::Idle));
        assert!(failure(&answers).unwrap().contains("timing finder stopped"));
    }

    #[test]
    fn cancelled_worker_is_drained_before_a_replacement_can_start() {
        let (search_send, search_receive) = std::sync::mpsc::channel();
        let mut finder = Finder {
            state: State::Finding {
                ticket: crate::test_support::ticket(),
                work: search_receive,
                cancelled: Arc::default(),
            },
            ..Finder::default()
        };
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
        let mut finder = Finder {
            state: State::Finding {
                ticket: crate::test_support::ticket(),
                work: receive,
                cancelled: Arc::default(),
            },
            ..Finder::default()
        };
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
        let mut finder = Finder {
            state: State::Downloading {
                job: job(Tracker::BeatThis),
                work: receive,
                cancelled: Arc::default(),
            },
            ..Finder::default()
        };
        send.send(Progress::Weights(Err("server refused the request".into())))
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
        let mut finder = Finder {
            state: State::Downloading {
                job: job(Tracker::BeatThis),
                work: receive,
                cancelled: Arc::default(),
            },
            ..Finder::default()
        };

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
        let mut finder = Finder {
            state: State::Finding {
                ticket: crate::test_support::ticket(),
                work: receive,
                cancelled: Arc::default(),
            },
            ..Finder::default()
        };

        finder.find(
            another_ticket(),
            PathBuf::from("/songs/b.ogg"),
            None,
            TicksPerBeat::default(),
            None,
            Tracker::BeatThis,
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
        let mut finder = Finder {
            state: State::Finding {
                ticket,
                work: receive,
                cancelled: Arc::default(),
            },
            ..Finder::default()
        };
        let mut answers = Vec::new();
        finder.find(
            ticket,
            PathBuf::from("/songs/a.ogg"),
            None,
            TicksPerBeat::default(),
            None,
            Tracker::BeatThis,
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
        let mut finder = Finder {
            state: State::Downloading {
                job: job(Tracker::BeatThis),
                work: receive,
                cancelled: Arc::default(),
            },
            ..Finder::default()
        };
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
                result: TimingJob::WeightsProgress(_),
                ..
            }]
        ));
    }

    #[test]
    fn a_refused_new_ticket_can_retry_after_the_old_worker_stops() {
        let first = crate::test_support::ticket();
        let second = another_ticket();
        let (send, receive) = std::sync::mpsc::channel();
        let mut finder = Finder {
            state: State::Finding {
                ticket: first,
                work: receive,
                cancelled: Arc::default(),
            },
            ..Finder::default()
        };
        finder.cancel();
        let mut answers = Vec::new();
        finder.find(
            second,
            PathBuf::from("/songs/b.ogg"),
            None,
            TicksPerBeat::default(),
            None,
            Tracker::BeatThis,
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
        let mut finder = Finder {
            state: State::Finding {
                ticket: crate::test_support::ticket(),
                work: receive,
                cancelled: Arc::default(),
            },
            ..Finder::default()
        };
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
        let mut finder = Finder {
            state: State::Finding {
                ticket: crate::test_support::ticket(),
                work: receive,
                cancelled: Arc::default(),
            },
            ..Finder::default()
        };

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
        let mut finder = Finder {
            state: State::Finding {
                ticket: crate::test_support::ticket(),
                work: receive,
                cancelled: Arc::default(),
            },
            ..Finder::default()
        };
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
        let expected = format!("{:x}", Sha256::digest(&bytes));
        let mut output = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();

        copy_weights(
            &mut Cursor::new(&bytes),
            &mut output,
            Some(u64::try_from(bytes.len()).unwrap()),
            &expected,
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
        let expected = format!("{:x}", Sha256::digest(b"weights"));
        for length in [None, Some(0)] {
            let mut output = Vec::new();
            let (send, receive) = std::sync::mpsc::channel();
            copy_weights(
                &mut Cursor::new(b"weights"),
                &mut output,
                length,
                &expected,
                &send,
            )
            .unwrap();
            assert_eq!(output, b"weights");
            assert!(receive.try_recv().is_err());
        }
    }

    #[test]
    fn a_weight_stream_matching_its_expected_hash_is_accepted() {
        let expected = format!("{:x}", Sha256::digest(b"weights"));
        let mut output = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();

        copy_weights(
            &mut Cursor::new(b"weights"),
            &mut output,
            Some(7),
            &expected,
            &send,
        )
        .unwrap();

        assert_eq!(output, b"weights");
        drop(receive);
    }

    #[test]
    fn a_weight_stream_with_the_wrong_hash_is_refused_even_when_its_length_matches() {
        let expected = format!("{:x}", Sha256::digest(b"weights"));
        let mut output = Vec::new();
        let (send, receive) = std::sync::mpsc::channel();

        let error = copy_weights(
            &mut Cursor::new(b"weightz"),
            &mut output,
            Some(7),
            &expected,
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

        let expected = format!("{:x}", Sha256::digest(b"partial"));
        let error = copy_weights(
            &mut Cursor::new(b"partial"),
            &mut output,
            Some(10),
            &expected,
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
        let expected = format!("{:x}", Sha256::digest(b"weights"));
        let error = copy_weights(
            &mut Cursor::new(b"weights"),
            &mut FailingWriter,
            Some(7),
            &expected,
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
        let expected = format!("{:x}", Sha256::digest(b"weights"));
        let error =
            copy_weights(&mut FailingReader, &mut output, Some(7), &expected, &send).unwrap_err();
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
    fn the_models_timing_points_become_sections_and_a_bar_of_no_beats_is_refused() {
        use charter_mapperatorinator_burn::TimingPoint;
        let point = |offset_us, ms_per_beat, meter| TimingPoint {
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
        use charter_mapperatorinator_burn::TimingPoint;
        for ms_per_beat in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::from_bits(1)] {
            let error = sections(&[TimingPoint {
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
