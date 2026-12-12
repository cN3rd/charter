---
type: Design Topic
title: Audio playback
description: Rust audio transport crates, Charter's kira + symphonia-wrap + timestretch pipeline, and unmeasured scrubbing precision.
tags: [topic, stack, audio, open]
status: draft
---

# Audio playback

Which Rust crate should drive audio transport and scrubbing, given that charting requires accurate
seeking and stable playhead reporting rather than fire-and-forget playback?

## Candidates

| Crate | Role | Licence |
|---|---|---|
| `symphonia` | Pure-Rust demux and decode (FLAC, MP3/MPA, AAC, Vorbis, WAV, ISO-MP4, OGG, PCM, AIFF, CAF, ALAC, ADPCM) | MPL-2.0 |
| `cpal` | Low-level cross-platform I/O (ASIO, WASAPI, CoreAudio, ALSA) | MIT/Apache-2.0 |
| `rodio` | High-level playback over `cpal` + `symphonia`; sources, mixing, speed control | MIT/Apache-2.0 |
| `kira` | Sample-accurate seeking, tweens, clocks, effect chains, playback-rate changes, spatial | MIT/Apache-2.0 |

Because both `rodio` and `kira` sit on `cpal` and can consume decoded PCM frames, the decode layer
is independent of the playback engine.

## Current Charter behavior

Charter uses `symphonia` (`symphonia-wrap`) for sans-io decoding in `charter-audio`, `kira` over
`cpal` for output transport in `charter-app`, and `timestretch` for streaming slowed/pitch-locked
playback (see [Audio and playback](../../audio.md) and [time stretch](time-stretch.md)). The UI
never touches the audio device directly; playback, seeking and rate control pass through
`charter-session` requests and host playhead reports.

## Evidence and open questions

- **Observed / asserted:** `kira`'s documented sample-accurate seeking and clocks vs `rodio`'s
  simpler model are **observed** from API docs; whether those differences hold up better in
  practice under rapid scrubbing is **asserted**.
- **Unrun benchmark:** the planned rapid-scrubbing accuracy and playhead-drift benchmark
  comparing `kira` against `rodio` (or custom `cpal` output) remains unrun.

Related: [dependency dylib](dependency-dylib.md), [codec support](codec-support.md),
[time stretch](time-stretch.md), [input latency calibration](input-latency-calibration.md).
