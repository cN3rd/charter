---
type: Constraint
title: Audio timing physics
description: Millisecond-scale timing floors, transport boundaries and non-invertible timing maps.
tags: [constraints, audio, timing, sync]
status: draft
---

# Audio timing physics

Physical and mathematical limits that bound synchronisation accuracy regardless of editor
architecture.

## MP3 start delay

**Encoder and decoder start delay can separate the decoded sample origin from the playback and
export origin by tens of milliseconds.** Three origins must be reconciled:

1. Waveform sample zero
2. Playback seek zero
3. Export zero

If they disagree, every chart synced against the waveform lands off by that offset on export.
This effect is noted in [Tempora](../editors/tempora.md)'s source comments; the exact magnitude
across decoders was not measured for Charter.

**Current Charter behaviour:** `charter-audio` decodes audio once through `symphonia` into a
shared stereo PCM `Track`, which feeds waveform peaks, spectrogram frames, onset detection and
`kira` playback alike (see [Audio and playback](../../audio.md)). That keeps Charter's own
waveform and playback origins aligned, but does not eliminate encoder/decoder delay when an
external game decodes an exported or sidecar MP3/M4A file with a different decoder.

## Transport boundaries

Real-time recording requires four conditions simultaneously: loaded audio, at least one timing
segment, timestamp capture at the input boundary, and an available timing or audio clock. Without
all four, capture has nothing to anchor to.

Input latency, playback synchronisation, keysound and metronome scheduling, and multi-stem drift
belong to the audio/transport contract rather than the UI layer.

## Non-invertible timing

Stops, delays and warps prevent a bijection between audio time and musical position. A warp maps
many ticks to one audio time; during a stop or delay, audio time advances without advancing ticks.
Mapping time back to ticks therefore requires an explicit pause/warp policy rather than an
ordinary inverse function.

**Current Charter behaviour:** `TimingView::latest_tick_by` in `charter-document` resolves an
audio moment to the latest tick reached at or before that moment (see
[Chart format](../../format.md)). Any feature that needs an earlier tick or a beat boundary
(such as selection boxes in the notefield) layers that rule explicitly on top.
