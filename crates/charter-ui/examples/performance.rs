//! Repeatable, headless CPU measurements of editing and drawing a large song.
//!
//! Run with `cargo run --release -p charter-ui --example performance`.
//! Setup, validation, audio-peak generation and the paired undo after each edit are
//! outside the edit timer. Frame timing includes egui layout, paint and tessellation,
//! comparing idle frames with one worker computing real peaks, spectrum and onsets.
//! GPU rendering, audio decoding and model inference are excluded.

use std::hint::black_box;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use charter_audio::{Onset, Peaks, Spectrum, Track};
use charter_document::Kind;
use charter_document::{Bpm, LaneCount, LaneIndex, Position, Tick, ValidDocument};
use charter_editor::{KeepNotes, Song};
use charter_session::{Action, Answer, AudioJob, Request, Session};
use charter_stepmania::demo;
use charter_ui::Window;

/// Number of notes in the chart, spread evenly across five minutes.
const NOTES: usize = 12_000;
/// Runs excluded from each result to warm caches and the egui context.
const WARMUP: usize = 5;
/// Timed edit/undo pairs per operation.
const SAMPLES: usize = 30;
/// Minimum timed frames after warmup; concurrent runs also require analysis progress.
const FRAMES: usize = 120;
/// Duration of the synthetic analysis, in seconds.
const AUDIO_SECONDS: usize = 300;
/// Sample rate of the synthetic waveform, in Hz.
const RATE: u32 = 44_100;

/// Builds an editable StepMania chart using the demo's already-valid settings.
#[expect(
    clippy::expect_used,
    clippy::arithmetic_side_effects,
    reason = "fixed-size example data must fail loudly if the fixture ceases to be valid"
)]
fn document() -> ValidDocument {
    let mut document = demo::song().into_document();
    document.charts.truncate(1);
    document.markers.clear();
    document.timing.anchors.truncate(1);
    document.timing.events.clear();
    document.timing.tempo = Bpm::try_from(120.0).expect("fixed tempo");
    let chart = document.charts.first_mut().expect("demo has a chart");
    let mut tap = chart
        .objects
        .iter()
        .find(|object| object.kind == Kind::Tap)
        .expect("demo has a tap")
        .clone();
    tap.sample = None;
    tap.children.clear();
    chart.objects = (0..NOTES)
        .map(|index| {
            let mut object = tap.clone();
            object.tick = Tick::new(i32::try_from(index * 48).expect("notes fit ticks"));
            object.position = Position::Lane {
                index: LaneIndex::new(u16::try_from(index % 4).expect("four lanes")),
                width: LaneCount::ONE,
            };
            object
        })
        .collect();
    ValidDocument::new(document).expect("synthetic chart validates")
}

/// Reports observed CPU durations without asserting a machine-dependent threshold.
#[expect(
    clippy::indexing_slicing,
    clippy::integer_division,
    clippy::arithmetic_side_effects,
    clippy::print_stdout,
    reason = "nonempty samples and integer percentile ranks are fixed by the example"
)]
fn report(name: &str, durations: &[Duration]) {
    let mut micros: Vec<u128> = durations.iter().map(Duration::as_micros).collect();
    micros.sort_unstable();
    let median = micros[micros.len() / 2];
    let p95 = micros[micros.len() * 95 / 100];
    println!("{name}: n={} median={median}us p95={p95}us", micros.len());
}

/// Times each edit and its undo separately; the song is restored before the next iteration.
#[expect(
    clippy::expect_used,
    reason = "a refused edit invalidates the benchmark scenario"
)]
fn measure(
    name: &str,
    song: &mut Song,
    mut edit: impl FnMut(&mut Song) -> Result<(), charter_editor::Refusal>,
) {
    let mut edits = Vec::with_capacity(SAMPLES);
    let mut undos = Vec::with_capacity(SAMPLES);
    for iteration in 0..WARMUP + SAMPLES {
        let start = Instant::now();
        edit(song).expect("edit accepted");
        let elapsed = start.elapsed();
        let undo_start = Instant::now();
        song.undo().expect("edit undone");
        let undo_elapsed = undo_start.elapsed();
        if iteration >= WARMUP {
            edits.push(elapsed);
            undos.push(undo_elapsed);
        }
    }
    report(name, &edits);
    report(&format!("{name} undo"), &undos);
}

/// Collect frames until the sample minimum and concurrent-analysis progress are both met.
fn collect_frames(
    mut frame: impl FnMut() -> Duration,
    analysis: Option<&Receiver<()>>,
) -> Result<(Vec<Duration>, usize), TryRecvError> {
    let progress = || {
        let mut completed = 0_usize;
        if let Some(analysis) = analysis {
            loop {
                match analysis.try_recv() {
                    Ok(()) => completed = completed.saturating_add(1),
                    Err(TryRecvError::Empty) => break,
                    Err(why @ TryRecvError::Disconnected) => return Err(why),
                }
            }
        }
        Ok(completed)
    };
    for _ in 0..WARMUP {
        frame();
    }
    // Work finished before timed frames cannot establish concurrent progress.
    progress()?;
    let mut frames = Vec::with_capacity(FRAMES);
    let mut completed = 0_usize;
    while frames.len() < FRAMES || (analysis.is_some() && completed == 0) {
        frames.push(frame());
        completed = completed.saturating_add(progress()?);
    }
    Ok((frames, completed))
}

/// Run real waveform, spectrum and onset analysis while the caller measures frames.
#[expect(
    clippy::expect_used,
    reason = "a failed analysis worker invalidates the concurrent benchmark"
)]
fn with_analysis<T>(track: &Track, draw: impl FnOnce(&Receiver<()>) -> T) -> T {
    std::thread::scope(|scope| {
        let (keep_running, stop) = mpsc::channel::<()>();
        let (send, receive) = mpsc::channel();
        let worker = scope.spawn(move || {
            while matches!(stop.try_recv(), Err(TryRecvError::Empty)) {
                black_box(Peaks::of(track));
                black_box(Spectrum::of(track));
                black_box(charter_audio::onsets(track));
                if send.send(()).is_err() {
                    break;
                }
            }
        });
        receive
            .recv()
            .expect("analysis must complete before sampling");
        let measured = draw(&receive);
        drop(keep_running);
        worker.join().expect("analysis worker must finish cleanly");
        measured
    })
}

/// Measures release-mode editing and full headless UI frames.
#[expect(
    clippy::expect_used,
    clippy::print_stdout,
    clippy::arithmetic_side_effects,
    clippy::integer_division,
    clippy::too_many_lines,
    clippy::wildcard_enum_match_arm,
    reason = "fixed benchmark setup and reporting deliberately fail on invalid fixtures"
)]
fn main() {
    static PLUGIN: charter_stepmania::Plugin = charter_stepmania::Plugin;
    const PLUGINS: &[&dyn charter_plugin::RulesetPlugin] = &[&PLUGIN];

    let document = document();
    let bytes = document.to_json().expect("synthetic chart serializes");
    let mut song = Song::new(document, PLUGINS);
    assert!(song.read_only().is_none(), "plugin must accept the song");
    assert_eq!(
        song.chart().expect("chart").objects.len(),
        NOTES,
        "the chart must retain all synthetic notes"
    );
    println!("chart: {NOTES} notes, 300s at 120 BPM; warmup={WARMUP} samples={SAMPLES}");

    measure("toggle", &mut song, |song| {
        song.toggle(Tick::new(600_000), LaneIndex::new(0), Kind::Tap)
            .map(|_| ())
    });

    let clip: Vec<_> = song
        .chart()
        .expect("chart")
        .objects
        .iter()
        .take(32)
        .cloned()
        .collect();
    measure("paste 32", &mut song, |song| {
        song.paste(&clip, Tick::new(650_000)).map(|count| {
            assert_eq!(count, clip.len(), "paste must add the whole batch");
        })
    });

    song.keep_notes(KeepNotes::OnBeats);
    measure("set BPM", &mut song, |song| {
        song.set_bpm(Bpm::try_from(121.0).expect("fixed BPM"))
    });

    let mut session = Session::new(PLUGINS);
    session.answer(Answer::Opened {
        path: PathBuf::from("synthetic.chart"),
        bytes,
    });
    assert_eq!(
        session
            .song()
            .expect("opened song")
            .chart()
            .expect("chart")
            .objects
            .len(),
        NOTES,
        "the session must open the full chart"
    );
    session.update(Action::CheckAudio);
    let ticket = session
        .take_requests()
        .into_iter()
        .find_map(|request| match request {
            Request::LoadAudio { ticket, .. } => Some(ticket),
            _ => None,
        })
        .expect("song requests audio");
    let file = session
        .opened()
        .expect("open")
        .editing
        .audio_file()
        .expect("audio");
    session.answer(Answer::Audio {
        ticket,
        result: AudioJob::Ready {
            file: file.clone(),
            seconds: 300.0,
        },
    });
    // Synthetic clicks keep the waveform and onset lanes populated for the full five minutes.
    let rate = usize::try_from(RATE).expect("sample rate fits usize");
    let audio_frames = rate * AUDIO_SECONDS;
    let track = Track::from_frames(
        RATE,
        (0..audio_frames)
            .map(|frame| {
                if frame % (rate / 2) < 64 {
                    [0.5, 0.5]
                } else {
                    [0.0, 0.0]
                }
            })
            .collect(),
    );
    let peaks = Arc::new(Peaks::of(&track));
    session.answer(Answer::Audio {
        ticket,
        result: AudioJob::WaveformReady {
            file: file.clone(),
            peaks,
        },
    });
    let onsets: Arc<[Onset]> = (0..AUDIO_SECONDS * 2)
        .map(|index| Onset {
            seconds: f64::from(u32::try_from(index).expect("onset fits u32")) / 2.0,
            strength: 1.0,
        })
        .collect();
    session.answer(Answer::Audio {
        ticket,
        result: AudioJob::OnsetsReady {
            file: file.clone(),
            onsets,
        },
    });
    assert!(
        session.analysis().waveform.is_some(),
        "waveform must be active"
    );
    assert_eq!(
        session
            .analysis()
            .onsets(Some(&file))
            .expect("onsets must be active")
            .len(),
        AUDIO_SECONDS * 2,
        "all synthetic onsets must be active"
    );

    let ctx = egui::Context::default();
    let mut window = Window::new();
    let mut frame_number = 0_u32;
    let mut draw = || {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            time: Some(f64::from(frame_number) / 60.0),
            ..egui::RawInput::default()
        };
        frame_number = frame_number.saturating_add(1);
        let start = Instant::now();
        let output = ctx.run_ui(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| window.ui(ui, &mut session));
        });
        black_box(ctx.tessellate(output.shapes, output.pixels_per_point));
        start.elapsed()
    };
    let (idle_frames, _) = collect_frames(&mut draw, None).expect("idle frames need no worker");
    report(
        "headless frame (layout + paint + tessellation)",
        &idle_frames,
    );
    let (busy_frames, completed) = with_analysis(&track, |progress| {
        collect_frames(&mut draw, Some(progress)).expect("analysis must stay active while sampling")
    });
    assert!(
        completed > 0,
        "concurrent frames must overlap real analysis"
    );
    report("headless frame + audio analysis worker", &busy_frames);
    println!(
        "analysis: one worker; {completed} full {AUDIO_SECONDS}s peaks/spectrum/onsets passes \
         completed during {} timed frames",
        busy_frames.len()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_frames_require_progress_after_warmup_even_past_the_sample_minimum() {
        let (send, receive) = mpsc::channel();
        let mut calls = 0;
        let (frames, completed) = collect_frames(
            || {
                calls += 1;
                if calls == 1 || calls == WARMUP + FRAMES + 3 {
                    send.send(()).unwrap();
                }
                Duration::from_micros(7)
            },
            Some(&receive),
        )
        .unwrap();
        assert_eq!(frames.len(), FRAMES + 3);
        assert_eq!(completed, 1);
        assert!(
            frames
                .iter()
                .all(|duration| *duration == Duration::from_micros(7))
        );
    }

    #[test]
    fn a_disconnected_analysis_worker_cannot_be_reported_as_a_concurrent_run() {
        let (send, receive) = mpsc::channel();
        drop(send);
        assert!(collect_frames(|| Duration::ZERO, Some(&receive)).is_err());
    }

    #[test]
    fn real_analysis_keeps_producing_results_while_the_caller_runs() {
        let track = Track::from_frames(44_100, vec![[0.5, 0.25]; 2048]);
        with_analysis(&track, |progress| {
            assert_eq!(progress.recv(), Ok(()));
            assert_eq!(progress.recv(), Ok(()));
        });
    }
}
