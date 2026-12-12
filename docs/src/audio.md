---
type: Reference
title: Audio and playback
description: Decoding, progressive analysis, source identity, playback clocks and click mixing.
tags: [audio, playback, architecture]
status: draft
---

# Audio and playback

The session decides what should play. The host prepares the samples and owns the output
device. DSP results are data, not a player or a UI task. For controls and latency calibration,
see [Listening](guide/listening.md); for model inference, see
[Automatic timing](autotiming.md).

## Ownership

| Owner | Data and work |
|---|---|
| `charter-audio` | Decoded `Track`s, sample rates, waveform peaks, spectra, onsets, tags, resampling, click sounds and mixing. No device or egui. |
| `charter-editor::playback` | Transport modes, speed, loop regions, click placement and device-independent playback transitions. |
| `charter-session` | Current audio identity, accepted analysis, settings and playback requests. |
| App `AudioPreparation` | The current decode/analysis activity and its result stream. |
| App `Player` | Accepted playable samples, output device and active playback/preview handles. |
| App `stretch` | Time-stretched streaming audio, clock conversion and stretcher-lead compensation. |

## Decode once, publish progressively

`Track::decode` takes file bytes and an optional extension hint. Symphonia identifies and
decodes the audio into shared stereo `f32` frames at the source sample rate. Mono duplicates
its channel; multichannel input currently takes its first two channels rather than a surround
downmix. A damaged packet that the decoder identifies as a decode error is skipped; other
decode errors are reported. This is a playback policy, not a lossless conversion guarantee.

`SampleRate` accepts nonzero rates up to 768 kHz. A frame contains left and right samples;
frames, individual channel samples and seconds must not be interchanged. Resampling and
mixing to mono for analysis do not change the original track held for playback.

The preparation worker sends results in this order:

1. A valid cached waveform, when available, can be shown before decoding finishes.
2. Successful decoding makes the track playable. New waveform peaks accompany that result
   when no usable cache existed.
3. Spectrum analysis arrives.
4. Cached or newly computed onsets complete preparation.

The host accepts the track into `Player` as soon as step 2 succeeds. A later analysis failure
is reported separately and leaves that audio playable. Decode failure and a disconnected
worker are terminal outcomes, not successful empty analyses. The preparation state records
whether playback became available before failure.

Cancelling preparation drops delivery from the superseded worker. An in-progress decode or
analysis step can finish, including cache writes, before that worker stops at its next failed
send. The [session lifecycle](session.md) decides which results are still applicable.

## Identity and caches

A preparation and its accepted player track carry the selected file and an audio-load
`Ticket`. Both must match before automatic timing can borrow the original-rate `Arc<Track>`.
Reopening the same path creates a new generation; path equality alone must not lend it the
previous generation's samples. If a matching decode is unavailable, the timing host can
decode its own source.

Waveform and onset caches live under the project's `cache/` directory, retaining the audio's
project-relative path with `.peaks` or `.onsets` appended. An audio path outside the project,
or one containing non-normal relative components, is not given a cache path. Invalid,
obsolete or mismatched cache data is recomputed. Cache read/write failure does not make the
source audio unusable.

Cache matching uses a 64-bit FNV-1a fingerprint of the audio bytes. This detects ordinary
source changes; it is not a security checksum. It is distinct from the SHA-256 verification
used for downloaded tools and model files in [Packaging](packaging.md).

## Analysis used by the view

Waveforms retain the minimum and maximum across both channels in 64-frame blocks, then build
successively coarser levels. Drawing selects an appropriate level instead of scanning the
whole decoded track for every visible column. Only the finest level needs to be cached.

`Spectrum` measures 48 logarithmically spaced bands nominally spanning 30 Hz to 16 kHz, limited
by the source's available FFT bins. Frames are centred every 5 ms, using a 2,048-sample Hann
window. Band power is scaled into bytes over an 80 dB range relative to the track's loudest
band, with a near-silence floor. These are visualization levels, not calibrated loudness or
an assertion of 5 ms frequency resolution.

Onset detection mixes to mono and uses positive spectral flux from 512-sample frames with a
128-sample hop. Prominent peaks are refined between frames and then against the local attack
envelope. Their strength is relative to the strongest detected onset. Detected transients
help align a grid; they are not proof that a musical beat occurred, and synthetic-test
precision is not a general accuracy guarantee for mixed music.

## Source time and playback time

The editor's rate ranges from 0.1 to 4.0, rounded to whole percentages. Rate changes playback,
not chart ticks or timing. Alternate speed retains the normal rate to restore afterward.
Transport modes distinguish cursor-following playback, audition, a bounded snippet and a
loop; a loop interval must have positive duration.

The public playhead is seconds in the original audio. For a stretched stream playing at rate
`r`:

```text
source seconds = stream seconds * r
stream seconds = source seconds / r
```

The player applies that conversion to playheads, seeks and loop bounds. Treating Kira's
stretched-stream clock as source time would move the cursor and looping points at the wrong
speed.

Pitch preservation uses `timestretch`'s wide-range keylock between 0.1x and 2.0x. Slower rates
chain engines because each keylock stage reaches only 0.5x; above 2.0x pitch follows speed.
The host stretches incrementally on Kira's decoding thread rather than preparing an entire
slowed copy before playback.

Stretcher lookahead introduces a lead that the engine does not report. Charter measures it
with a calibration signal and caches the result by rate, sample rate and pitch mode. Seeking
rebuilds the chain and offsets the feed, adding initial silence when compensation would
otherwise require samples before the source. This compensates the stretcher, not the audio
device's output latency. The current implementation also notes a measured 0.6-2.3 dB level
drop in stretched playback; gain compensation remains a deliberate deferral, not an
automatically applied correction.

## Metronome and note ticks

The editor schedules note heads and grid clicks in source-audio time. Only notes on shown
layers supply ticks; hidden or ghosted layers do not. Beat, downbeat and subdivision clicks
have distinct roles. Music, ticks, metronome and subdivision levels retain separate gains.

Tuned-lane ticks use the note's lane-span midpoint relative to the field's centre. Adjacent
lanes are 200 cents apart up to seven lanes; wider fields narrow the step to
`1200 / (lanes - 1)` cents so the total span stays within an octave. The rounded offset is
clamped to +/-1200 cents. Tuning changes the tick's playback speed, so a higher tick is also
shorter; it does not change the music's rate.

Nine metronome kits each provide an embedded accent/beat WAV pair. Four embedded note-tick
sounds are `clap`, `finish`, `normal` and `soft_clap`; the `Click` and `Beep` ticks are generated
at runtime instead. The WAVs are CC0-licensed. Their `PROVENANCE.md` files under
`crates/charter-audio/assets/clicks/` and `hitsounds/` record independent synthesis and
deterministic regeneration.

At changed speed, clicks are mixed **after** stretching the music so their own duration and
pitch remain unchanged. Without pitch preservation, changed-speed playback with clicks still
uses the tape-mode stream for that separation. Ordinary playback without that requirement
can use Kira's static sound path. At normal speed, mixing clicks currently copies the track;
the source comments reserve independent click playback if that cost becomes material.

Metronome previews have their own handle and can coexist with music. Preview failure reports
an error without ending the music. The output device opens on demand, not when merely
loading or editing a song, and a failed initialization is retried on a later request.

## Implementation and tests

The preparation and playback lifecycle tests live beside
`crates/charter-app/src/audio_preparation.rs` and `player.rs`; stretch tests exercise clock,
pitch and transient alignment in `stretch.rs`. DSP tests live beside each implementation in
`crates/charter-audio/src/`. They use in-memory signals and host abstractions rather than an
audio device. Device and operating-system latency remain outside those guarantees; the
[audio-timing research](research/constraints/audio-timing-physics.md) records that boundary.
