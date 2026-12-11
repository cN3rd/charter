---
type: Open Decision
title: Performance targets
description: Proposed frame, latency and jitter budgets, none of which have been validated against users.
tags: [topic, ux, performance, open]
status: draft
---

# Performance targets

## Proposed figures

Earlier research states these as requirements:

| Metric | Target |
|---|---|
| Frame rate | 60 fps |
| Frame time p95 | <= 16.6 ms |
| Frame time p99 | <= 24 ms |
| Input to visible highlight, p95 | <= 50 ms |
| Playhead jitter | <= one frame, roughly 16 ms |
| Test chart | 5 minutes, 10,000 notes |
| Acceptance span | 32 bars of playback and editing |
| Hardware | low-end GPU |

## Open decision

Whether these are the right numbers, and whether they are gates or aspirations.

50 ms input-to-highlight is a notably loose budget for a tool whose users are working to
millisecond precision on the audio axis. Whether visual feedback latency and timing precision are
felt as the same thing is exactly the untested question.

## Evidence

Grade: **asserted**. Earlier research is explicit that these came from an internal design document,
and that whether they produce the intended subjective feel requires user testing that was never
done.

## Repeatable CPU measurements

Run `just performance` to measure editing and headless drawing in release mode. The harness
builds a 12,000-note chart spanning five minutes at 120 BPM, with synthetic waveform and onset
analysis loaded. Setup is outside the timers. Five warmup iterations precede 30 samples of
each edit and its undo, and at least 120 frames at 1280 by 800 pixels.

Frames run first without a worker, then with one scoped CPU worker repeatedly calculating
`Peaks::of`, `Spectrum::of` and `onsets` over the same five-minute, 44.1 kHz stereo track.
The worker completes one pass before warmup. Completions during warmup are discarded; timed
sampling continues until both 120 frames and another completed analysis pass have been observed.
The output reports the actual frame and pass counts, and a disconnected worker fails the run.
The worker is stopped and joined before returning. No model weights, files or audio device are
needed. Analysis outputs are consumed on the worker, not uploaded into the view.

A Linux run on an Intel Core i9-12900H on 2026-10-30 produced:

| Operation | Median | p95 |
|---|---|---|
| Toggle one note | 1.70 ms | 2.24 ms |
| Undo toggle | 1.33 ms | 1.91 ms |
| Paste 32 notes | 1.29 ms | 1.71 ms |
| Undo paste | 1.30 ms | 1.71 ms |
| Change BPM, keeping notes on beats | 1.28 ms | 1.62 ms |
| Undo BPM change | 1.25 ms | 1.76 ms |
| Headless frame, no worker (120 samples) | 4.68 ms | 5.12 ms |
| Headless frame, concurrent audio analysis (180 samples) | 3.14 ms | 3.71 ms |

One full analysis pass completed during the concurrent run's timed frames. The lower concurrent
times are not evidence that analysis makes drawing faster: these sequential runs do not control
CPU frequency, core placement or cache warming, and their sample counts differ.

These are observations, not acceptance thresholds. Frames include egui layout, painting and
tessellation, but not GPU rendering or presentation. The concurrent workload exercises real audio
DSP, not decoding, neural timing inference, texture uploads or device playback. This does not
establish low-end hardware performance, input latency, playhead jitter or performance while
finding timing. In particular, the
[waveform and spectrogram rendering spike](waveform-rendering.md) remains incomplete. See also
[GUI framework](gui-framework.md).
