---
type: Evaluation
title: Editing and rendering evaluation
description: Recorded headless CPU timings and a historical spectrogram-rendering result, with their conditions and limits.
tags: [evaluation, performance, rendering]
status: draft
---

# Editing and rendering evaluation

These results can inform a performance comparison. They are observations, not acceptance
gates, and neither evaluation establishes end-to-end editing latency.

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

## Historical spectrogram rendering

An earlier implementation pass recorded whole-editor frame time falling from roughly
**`1.6`–`1.9 ms`** to **`~0.6 ms`** after replacing per-run rectangle strips with tiled GPU
textures, on one release build. This inherited observation has no reproducible setup recorded
here and is not a fresh measurement or a low-end GPU guarantee. It concerns the spectrogram,
not the waveform drawing path.

## Limits

These CPU timings are observations, not acceptance gates. They cover egui layout, painting and
tessellation only — **not** GPU rendering or presentation, texture uploads, audio decoding, device
playback, neural timing inference, input-to-photon latency, playhead jitter, or low-end GPU
behaviour. The historical spectrogram result does not fill those gaps.
