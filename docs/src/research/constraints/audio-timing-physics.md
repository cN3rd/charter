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
This effect is noted in [Tempora](https://github.com/teamkongehund/Tempora)'s source comments;
the exact magnitude across decoders was not measured for Charter.

Using the same decoded PCM for waveform analysis and playback avoids an *internal* difference in
origins (see [Audio and playback](../../audio.md)). It cannot guarantee that an external game's
decoder will place an exported or sidecar MP3/M4A at the same origin.

## Transport boundaries

Capturing a live note requires a loaded source, a usable timing map and an input timestamp
against the playback clock. A later UI frame's time is not the time the key was pressed.

Input latency, playback synchronisation, keysound and metronome scheduling, and multi-stem drift
belong to the audio/transport contract rather than the UI layer.

## Non-invertible timing

Stops, delays and warps prevent a bijection between audio time and musical position. A warp maps
many ticks to one audio time; during a stop or delay, audio time advances without advancing ticks.
Mapping time back to ticks therefore requires an explicit pause/warp policy rather than an
ordinary inverse function.

Charter chooses the latest tick reached at or before an audio moment as its default lookup policy
(see [Chart format](../../format.md)). A selection boundary or another feature may instead need
an earlier tick or a beat boundary; the default is not an ordinary inverse.
