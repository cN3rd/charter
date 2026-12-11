//! Preparation of a song's audio off the window thread, before and after it becomes playable.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};

use charter_audio::{Onset, Peaks, Spectrum, Track};
use charter_session::{Answer, AudioJob, Ticket};

use crate::disk::{Disk, Real};
use crate::player::Player;
use crate::report::chain;

/// Events emitted by one preparation worker, ordered by usefulness to the editor.
enum Progress {
    /// The worker has started; permits cancellation before the first read.
    Heartbeat,
    /// A valid cached envelope can be shown before decoding.
    Peaks(Peaks),
    /// A playable source and an envelope, if it was not cached.
    Decoded(Result<(Arc<Track>, Option<Peaks>), String>),
    /// Frequency analysis after playback becomes possible.
    Spectrum(Spectrum),
    /// Transients, the last analysis step.
    Onsets(Arc<[Onset]>),
}

/// Identity and result stream of a single worker.
struct Job {
    /// Session generation to which answers belong.
    ticket: Ticket,
    /// Source path, including the project folder when available.
    file: PathBuf,
    /// Progress received without waiting on the UI thread.
    receive: Receiver<Progress>,
}

/// Only one current preparation exists; a playable track may continue being analyzed.
enum Phase {
    /// No source is requested.
    Idle,
    /// The worker has not produced playable audio yet.
    Decoding(Job),
    /// Playback is available while analyses continue.
    Analyzing(Job),
    /// All results have been delivered.
    Ready {
        /// Session generation.
        ticket: Ticket,
        /// File whose decoded source may be lent to timing search.
        file: PathBuf,
    },
    /// Decoding failed and the error has already been reported.
    Failed {
        /// Session generation.
        ticket: Ticket,
    },
    /// Analysis ended unexpectedly, but its decoded audio remains playable.
    AnalysisFailed {
        /// Session generation.
        ticket: Ticket,
        /// Source whose decoded audio remains available to timing search.
        file: PathBuf,
    },
}

/// One audio job, including the analyses that continue after playback becomes available.
pub(crate) struct AudioPreparation {
    /// The active preparation or the outcome of its last generation.
    phase: Phase,
}

impl Default for AudioPreparation {
    fn default() -> Self {
        Self { phase: Phase::Idle }
    }
}

impl AudioPreparation {
    /// Begin a new generation, cancelling delivery of results from the previous one.
    pub(crate) fn start(&mut self, ticket: Ticket, file: Option<PathBuf>, project: Option<&Path>) {
        self.cancel();
        let Some(file) = file else {
            return;
        };
        let (send, receive) = std::sync::mpsc::channel();
        let project = project.map(Path::to_path_buf);
        let worker_file = file.clone();
        // ponytail: decoding itself cannot be interrupted; a superseded worker stops at its next
        // send, before further analysis. Add cooperative decode cancellation if overlap matters.
        std::thread::spawn(move || summarize(&Real, &worker_file, project.as_deref(), &send));
        self.phase = Phase::Decoding(Job {
            ticket,
            file,
            receive,
        });
    }

    /// Drain results and install decoded audio in the player as soon as it is available.
    pub(crate) fn update(&mut self, player: &mut Player, answers: &mut Vec<Answer>) -> bool {
        let phase = std::mem::replace(&mut self.phase, Phase::Idle);
        self.phase = match phase {
            Phase::Decoding(job) => Self::drain(job, false, player, answers),
            Phase::Analyzing(job) => Self::drain(job, true, player, answers),
            Phase::Idle => Phase::Idle,
            Phase::Ready { ticket, file } => Phase::Ready { ticket, file },
            Phase::Failed { ticket } => Phase::Failed { ticket },
            Phase::AnalysisFailed { ticket, file } => Phase::AnalysisFailed { ticket, file },
        };
        matches!(self.phase, Phase::Decoding(_) | Phase::Analyzing(_))
    }

    /// Identity of this preparation, including a retained successful or failed outcome.
    pub(crate) const fn ticket(&self) -> Option<Ticket> {
        match &self.phase {
            Phase::Idle => None,
            Phase::Decoding(job) | Phase::Analyzing(job) => Some(job.ticket),
            Phase::Ready { ticket, .. }
            | Phase::Failed { ticket }
            | Phase::AnalysisFailed { ticket, .. } => Some(*ticket),
        }
    }

    /// Lend the original decoded sample rate only for this file and generation.
    pub(crate) fn decoded_for(
        &self,
        player: &Player,
        file: &Path,
        ticket: Option<Ticket>,
    ) -> Option<Arc<Track>> {
        let current = match &self.phase {
            Phase::Analyzing(job) | Phase::Decoding(job) => {
                ticket == Some(job.ticket) && file == job.file
            }
            Phase::Ready {
                ticket: active,
                file: path,
            }
            | Phase::AnalysisFailed {
                ticket: active,
                file: path,
            } => ticket == Some(*active) && file == path,
            Phase::Idle | Phase::Failed { .. } => false,
        };
        current.then(|| player.decoded_for(file, ticket)).flatten()
    }

    /// Discard results from a superseded activity.
    pub(crate) fn cancel(&mut self) {
        self.phase = Phase::Idle;
    }

    /// Advance the active job until it has no more immediately available messages.
    fn drain(
        job: Job,
        mut analyzing: bool,
        player: &mut Player,
        answers: &mut Vec<Answer>,
    ) -> Phase {
        loop {
            let result = match job.receive.try_recv() {
                Ok(Progress::Heartbeat) => continue,
                Ok(Progress::Peaks(peaks)) => AudioJob::WaveformReady {
                    file: job.file.clone(),
                    peaks: Arc::new(peaks),
                },
                Ok(Progress::Decoded(Ok((track, peaks)))) => {
                    answers.push(Answer::Audio {
                        ticket: job.ticket,
                        result: AudioJob::Ready {
                            file: job.file.clone(),
                            seconds: track.seconds(),
                        },
                    });
                    if let Some(peaks) = peaks {
                        answers.push(Answer::Audio {
                            ticket: job.ticket,
                            result: AudioJob::WaveformReady {
                                file: job.file.clone(),
                                peaks: Arc::new(peaks),
                            },
                        });
                    }
                    player.accept(job.ticket, job.file.clone(), track);
                    analyzing = true;
                    continue;
                }
                Ok(Progress::Decoded(Err(why))) => {
                    answers.push(Answer::Audio {
                        ticket: job.ticket,
                        result: AudioJob::Failed {
                            file: job.file.clone(),
                            why,
                        },
                    });
                    return Phase::Failed { ticket: job.ticket };
                }
                Ok(Progress::Spectrum(spectrum)) => AudioJob::SpectrumReady {
                    file: job.file.clone(),
                    spectrum: Arc::new(spectrum),
                },
                Ok(Progress::Onsets(onsets)) => {
                    answers.push(Answer::Audio {
                        ticket: job.ticket,
                        result: AudioJob::OnsetsReady {
                            file: job.file.clone(),
                            onsets,
                        },
                    });
                    return Phase::Ready {
                        ticket: job.ticket,
                        file: job.file,
                    };
                }
                Err(TryRecvError::Empty) => {
                    return if analyzing {
                        Phase::Analyzing(job)
                    } else {
                        Phase::Decoding(job)
                    };
                }
                Err(TryRecvError::Disconnected) if analyzing => {
                    answers.push(Answer::Failed {
                        why: format!("audio analysis stopped for {}", job.file.display()),
                    });
                    return Phase::AnalysisFailed {
                        ticket: job.ticket,
                        file: job.file,
                    };
                }
                Err(TryRecvError::Disconnected) => {
                    answers.push(Answer::Audio {
                        ticket: job.ticket,
                        result: AudioJob::Failed {
                            file: job.file.clone(),
                            why: "loading stopped".to_owned(),
                        },
                    });
                    return Phase::Failed { ticket: job.ticket };
                }
            };
            answers.push(Answer::Audio {
                ticket: job.ticket,
                result,
            });
        }
    }
}

/// Read audio and progressively publish cached peaks, decoded playback, then analyses.
fn summarize(disk: &impl Disk, file: &Path, project: Option<&Path>, send: &Sender<Progress>) {
    if send.send(Progress::Heartbeat).is_err() {
        return;
    }
    let cache = cache_file(project, file, "peaks");
    let onset_cache = cache_file(project, file, "onsets");
    let bytes = match disk.read(file) {
        Ok(bytes) => bytes,
        Err(error) => {
            drop(send.send(Progress::Decoded(Err(chain(&error).to_string()))));
            return;
        }
    };
    let source = charter_audio::fingerprint(&bytes);
    let kept = cache
        .as_deref()
        .and_then(|path| kept_peaks(disk, path, source));
    let had = kept.is_some();
    if let Some(peaks) = kept
        && send.send(Progress::Peaks(peaks)).is_err()
    {
        return;
    }
    let extension = file.extension().and_then(|extension| extension.to_str());
    let audio = Track::decode(bytes, extension).map_err(|error| chain(&error).to_string());
    let audio = audio.map(|track| {
        let peaks = (!had).then(|| Peaks::of(&track));
        if let (Some(cache), Some(peaks)) = (&cache, &peaks) {
            keep_peaks(disk, cache, source, peaks);
        }
        (Arc::new(track), peaks)
    });
    let track = audio.as_ref().ok().map(|(track, _)| Arc::clone(track));
    if send.send(Progress::Decoded(audio)).is_err() {
        return;
    }
    let Some(track) = track else {
        return;
    };
    if send.send(Progress::Spectrum(Spectrum::of(&track))).is_err() {
        return;
    }
    let onsets = onset_cache
        .as_deref()
        .and_then(|path| kept_onsets(disk, path, source))
        .unwrap_or_else(|| {
            let found: Arc<[Onset]> = charter_audio::onsets(&track).into();
            if let Some(path) = &onset_cache {
                keep_onsets(disk, path, source, &found);
            }
            found
        });
    drop(send.send(Progress::Onsets(onsets)));
}

/// Cache path for audio within its project, never for a path outside it.
fn cache_file(project: Option<&Path>, audio: &Path, kind: &str) -> Option<PathBuf> {
    let project = project?;
    let relative = audio.strip_prefix(project).ok()?;
    if relative.file_name().is_none()
        || !relative
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
    {
        return None;
    }
    let mut name = relative.as_os_str().to_owned();
    name.push(".");
    name.push(kind);
    Some(project.join("cache").join(name))
}

/// Read a valid envelope for the fingerprint of this audio.
fn kept_peaks(disk: &impl Disk, cache: &Path, source: u64) -> Option<Peaks> {
    Peaks::from_bytes(&disk.read(cache).ok()?, source)
}

/// Preserve an envelope if the optional cache is writable.
fn keep_peaks(disk: &impl Disk, cache: &Path, source: u64, peaks: &Peaks) {
    drop(crate::disk::write_cache(
        disk,
        cache,
        &peaks.to_bytes(source),
    ));
}

/// Read valid cached transients for this audio's fingerprint.
fn kept_onsets(disk: &impl Disk, cache: &Path, source: u64) -> Option<Arc<[Onset]>> {
    charter_audio::onsets_from_bytes(&disk.read(cache).ok()?, source)
}

/// Preserve transients if the optional cache is writable.
fn keep_onsets(disk: &impl Disk, cache: &Path, source: u64, onsets: &[Onset]) {
    drop(crate::disk::write_cache(
        disk,
        cache,
        &charter_audio::onsets_to_bytes(onsets, source),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelling_audio_discards_pending_results() {
        let ticket = crate::test_support::ticket();
        let (send, receive) = std::sync::mpsc::channel();
        let mut activity = AudioPreparation {
            phase: Phase::Decoding(Job {
                ticket,
                file: "/s/a.wav".into(),
                receive,
            }),
        };
        assert_eq!(activity.ticket(), Some(ticket));
        activity.cancel();
        assert!(
            send.send(Progress::Decoded(Ok((
                Arc::new(Track::silence(1000, 1000)),
                None,
            ))))
            .is_err()
        );
        let mut player = Player::default();
        let mut answers = Vec::new();
        assert!(!activity.update(&mut player, &mut answers));
        assert_eq!(activity.ticket(), None);
        assert!(
            player
                .decoded_for(Path::new("/s/a.wav"), Some(ticket))
                .is_none()
        );
        assert!(answers.is_empty());
    }

    #[test]
    fn decoded_audio_becomes_playable_before_analysis_finishes() {
        let ticket = crate::test_support::ticket();
        let (send, receive) = std::sync::mpsc::channel();
        let track = Arc::new(Track::silence(1000, 2000));
        send.send(Progress::Decoded(Ok((Arc::clone(&track), None))))
            .unwrap();
        let mut activity = AudioPreparation {
            phase: Phase::Decoding(Job {
                ticket,
                file: "/s/a.wav".into(),
                receive,
            }),
        };
        let mut player = Player::default();
        let mut answers = Vec::new();
        assert!(activity.update(&mut player, &mut answers));
        assert!(Arc::ptr_eq(
            &player
                .decoded_for(Path::new("/s/a.wav"), Some(ticket))
                .unwrap(),
            &track
        ));
        assert!(matches!(activity.phase, Phase::Analyzing(_)));
        assert!(answers.iter().any(|answer| matches!(answer, Answer::Audio {
            ticket: got, result: AudioJob::Ready { file, .. }
        } if *got == ticket && file == Path::new("/s/a.wav"))));
        drop(send);
    }

    #[test]
    fn pending_decode_requests_another_frame_without_input() {
        let ticket = crate::test_support::ticket();
        let (send, receive) = std::sync::mpsc::channel();
        let mut activity = AudioPreparation {
            phase: Phase::Decoding(Job {
                ticket,
                file: "/s/a.wav".into(),
                receive,
            }),
        };
        let mut answers = Vec::new();
        assert!(activity.update(&mut Player::default(), &mut answers));
        assert!(answers.is_empty());
        drop(send);
    }

    #[test]
    fn a_stopped_analysis_reports_failure_without_discarding_playable_audio() {
        let ticket = crate::test_support::ticket();
        let (send, receive) = std::sync::mpsc::channel();
        let mut activity = AudioPreparation {
            phase: Phase::Decoding(Job {
                ticket,
                file: "/s/a.wav".into(),
                receive,
            }),
        };
        send.send(Progress::Decoded(Ok((
            Arc::new(Track::silence(1000, 1000)),
            None,
        ))))
        .unwrap();
        drop(send);
        let mut player = Player::default();
        let mut answers = Vec::new();
        assert!(!activity.update(&mut player, &mut answers));
        assert!(
            player
                .decoded_for(Path::new("/s/a.wav"), Some(ticket))
                .is_some()
        );
        assert!(answers.iter().any(
            |answer| matches!(answer, Answer::Failed { why } if why.contains("analysis stopped"))
        ));
        assert!(matches!(
            &activity.phase,
            Phase::AnalysisFailed { ticket: failed, file }
                if *failed == ticket && file == Path::new("/s/a.wav")
        ));
        assert!(
            activity
                .decoded_for(&player, Path::new("/s/a.wav"), Some(ticket))
                .is_some()
        );
        assert!(
            activity
                .decoded_for(&player, Path::new("/s/other.wav"), Some(ticket))
                .is_none()
        );
        assert!(
            activity
                .decoded_for(&player, Path::new("/s/a.wav"), None)
                .is_none()
        );
        activity.update(&mut player, &mut answers);
        assert_eq!(
            answers
                .iter()
                .filter(|answer| matches!(answer, Answer::Failed { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn a_failed_decode_reports_failure_once() {
        let ticket = crate::test_support::ticket();
        let (send, receive) = std::sync::mpsc::channel();
        send.send(Progress::Decoded(Err("invalid audio".to_owned())))
            .unwrap();
        drop(send);
        let mut activity = AudioPreparation {
            phase: Phase::Decoding(Job {
                ticket,
                file: "/s/a.wav".into(),
                receive,
            }),
        };
        let mut player = Player::default();
        let mut answers = Vec::new();
        assert!(!activity.update(&mut player, &mut answers));
        assert!(!activity.update(&mut player, &mut answers));
        assert!(matches!(answers.as_slice(), [Answer::Audio {
            result: AudioJob::Failed { file, why }, ..
        }] if file == Path::new("/s/a.wav") && why == "invalid audio"));
    }

    #[test]
    fn newly_computed_peaks_follow_playback_ready() {
        let ticket = crate::test_support::ticket();
        let (send, receive) = std::sync::mpsc::channel();
        send.send(Progress::Decoded(Ok((
            Arc::new(Track::silence(1000, 2000)),
            Some(Peaks::of(&Track::silence(1000, 2000))),
        ))))
        .unwrap();
        let mut activity = AudioPreparation {
            phase: Phase::Decoding(Job {
                ticket,
                file: "/s/a.wav".into(),
                receive,
            }),
        };
        let mut answers = Vec::new();
        activity.update(&mut Player::default(), &mut answers);
        assert!(matches!(
            answers.as_slice(),
            [
                Answer::Audio {
                    result: AudioJob::Ready { .. },
                    ..
                },
                Answer::Audio {
                    result: AudioJob::WaveformReady { .. },
                    ..
                },
            ]
        ));
        drop(send);
    }

    #[test]
    fn a_cached_waveform_arrives_before_decode_failure() {
        let disk = crate::disk::memory::Memory::with(&[("/s/a.wav", b"invalid")]);
        let path = Path::new("/s/a.wav");
        let fingerprint = charter_audio::fingerprint(b"invalid");
        let peaks = Peaks::of(&Track::silence(1000, 2000));
        keep_peaks(
            &disk,
            Path::new("/s/cache/a.wav.peaks"),
            fingerprint,
            &peaks,
        );
        let (send, receive) = std::sync::mpsc::channel();
        summarize(&disk, path, Some(Path::new("/s")), &send);
        assert!(matches!(receive.try_recv(), Ok(Progress::Heartbeat)));
        assert!(matches!(receive.try_recv(), Ok(Progress::Peaks(found)) if found == peaks));
        assert!(matches!(receive.try_recv(), Ok(Progress::Decoded(Err(_)))));
    }

    #[test]
    fn a_disconnected_decoder_reports_failure_once() {
        let ticket = crate::test_support::ticket();
        let (send, receive) = std::sync::mpsc::channel();
        drop(send);
        let mut activity = AudioPreparation {
            phase: Phase::Decoding(Job {
                ticket,
                file: "/s/a.wav".into(),
                receive,
            }),
        };
        let mut answers = Vec::new();
        let mut player = Player::default();
        assert!(!activity.update(&mut player, &mut answers));
        assert!(!activity.update(&mut player, &mut answers));
        assert!(
            matches!(answers.as_slice(), [Answer::Audio { result: AudioJob::Failed { why, .. }, .. }] if why == "loading stopped")
        );
    }

    #[test]
    fn nested_audio_caches_cannot_escape_the_project() {
        let project = Some(Path::new("/s/Song"));
        assert_eq!(
            cache_file(project, Path::new("/s/Song/assets/a.ogg"), "peaks"),
            Some(PathBuf::from("/s/Song/cache/assets/a.ogg.peaks"))
        );
        assert_eq!(
            cache_file(project, Path::new("/s/Song/../other/a.ogg"), "peaks"),
            None
        );
        assert_eq!(
            cache_file(project, Path::new("/music/a.ogg"), "peaks"),
            None
        );
    }

    #[test]
    fn damaged_cache_or_different_audio_fingerprint_is_not_reused() {
        let disk = crate::disk::memory::Memory::with(&[("/s/cache/a.wav.peaks", b"truncated")]);
        let path = Path::new("/s/cache/a.wav.peaks");
        assert!(kept_peaks(&disk, path, 4).is_none());
        let peaks = Peaks::of(&Track::silence(1000, 2000));
        keep_peaks(&disk, path, 4, &peaks);
        assert_eq!(kept_peaks(&disk, path, 4), Some(peaks));
        assert!(kept_peaks(&disk, path, 5).is_none());
    }

    #[test]
    fn kept_onsets_are_only_used_for_the_same_audio() {
        let disk = crate::disk::memory::Memory::default();
        let path = Path::new("/s/cache/a.wav.onsets");
        let onsets = [Onset {
            seconds: 0.5,
            strength: 1.0,
        }];
        keep_onsets(&disk, path, 4, &onsets);
        assert_eq!(kept_onsets(&disk, path, 4).as_deref(), Some(&onsets[..]));
        assert!(kept_onsets(&disk, path, 5).is_none());
    }

    #[test]
    fn completed_analysis_returns_to_ready_with_playable_audio() {
        let ticket = crate::test_support::ticket();
        let (send, receive) = std::sync::mpsc::channel();
        send.send(Progress::Decoded(Ok((
            Arc::new(Track::silence(1000, 2000)),
            None,
        ))))
        .unwrap();
        send.send(Progress::Spectrum(Spectrum::of(&Track::silence(
            1000, 2000,
        ))))
        .unwrap();
        send.send(Progress::Onsets(Arc::from([]))).unwrap();
        let mut activity = AudioPreparation {
            phase: Phase::Decoding(Job {
                ticket,
                file: "/s/a.wav".into(),
                receive,
            }),
        };
        let mut player = Player::default();
        let mut answers = Vec::new();
        assert!(!activity.update(&mut player, &mut answers));
        assert!(matches!(activity.phase, Phase::Ready { .. }));
        assert!(
            player
                .decoded_for(Path::new("/s/a.wav"), Some(ticket))
                .is_some()
        );
        assert!(answers.iter().any(|answer| matches!(
            answer,
            Answer::Audio {
                result: AudioJob::OnsetsReady { .. },
                ..
            }
        )));
        drop(send);
    }
}
