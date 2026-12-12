---
type: Design Topic
title: Performance targets
description: Proposed frame, latency and jitter budgets alongside repeatable headless CPU measurements from `just performance`.
tags: [topic, ux, performance, open]
status: draft
---

# Performance targets

What frame-time, input-latency and playhead-jitter budgets should Charter target, and what has
actually been measured so far?

## Proposed budgets (unvalidated)

Earlier research stated these figures from an internal design document:

| Metric | Proposed target |
|---|---|
| Frame rate | 60 fps |
| Frame time p95 | `<= 16.6 ms` |
| Frame time p99 | `<= 24 ms` |
| Input to visible highlight, p95 | `<= 50 ms` |
| Playhead jitter | `<= 1` frame (roughly `16 ms`) |
| Test chart | 5 minutes, 10,000 notes |
| Acceptance span | 32 bars of playback and editing |
| Hardware | low-end GPU |

**Evidence caveat:** grade **asserted**. Whether these targets match the subjective feel charters
need — and whether they act as hard release gates or aspirations — has never been user-tested.
In particular, `50 ms` input-to-highlight is notably loose for a tool where users judge audio
alignment in milliseconds; whether visual feedback delay and audio sync precision feel coupled is
untested.

## Repeatable CPU measurements (`just performance`)

`crates/charter-ui/examples/performance.rs` (invoked via `just performance`) measures release-mode
editing and headless egui frame preparation on a 12,000-note chart spanning five minutes at
120 BPM with synthetic waveform and onset analysis loaded (setup outside timers; 5 warmup passes,
30 samples per edit/undo, and at least 120 frames at `1280 × 800` px).

Frames run first without background work, then alongside one scoped CPU worker repeatedly running
`Peaks::of`, `Spectrum::of` and `onsets` over the five-minute, 44.1 kHz stereo track (one pass
before warmup; warmup completions discarded; timed loop continues until both 120 frames and
another completed analysis pass finish; outputs are consumed on the worker, not uploaded to a GPU).
No model weights, files or audio device are required.

Recorded Linux run on an Intel Core i9-12900H (2026-10-30):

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
times are **not** evidence that background analysis speeds up drawing: sequential runs do not pin
CPU frequency, core placement or cache state, and sample counts differ.

## What remains unmeasured

These CPU timings are observations, not acceptance gates. They cover egui layout, painting and
tessellation only — **not** GPU rendering or presentation, texture uploads, audio decoding, device
playback, neural timing inference, input-to-photon latency, playhead jitter, or low-end GPU
behaviour. The GPU rendering spike in [waveform rendering](waveform-rendering.md) and
[GUI framework](gui-framework.md) remains open.
