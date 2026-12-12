---
type: Reference
title: Audio and playback
description: Playable audio, optional analysis, source identity and the playback clock.
tags: [audio, playback, architecture]
status: draft
---

# Audio and playback

The session decides what should play; the host prepares samples and owns the output device.
Audio decoding and DSP have no device or UI dependency. For controls and latency calibration,
see [Listening](guide/listening.md); for model inference, see
[Automatic timing](autotiming.md).

## Ownership

The editor holds device-independent playback decisions, the session holds the song's current
audio identity and accepted analysis, and the host holds the preparation work and player.
Keeping playback separate from preparation lets the player use decoded samples while optional
analysis continues. It also lets a failed preview or analysis leave the music alone.

Separating decoding from transport keeps codec support independent of the playback engine.
The choice of `kira` was based on its documented seeking and clock facilities, not a measured
scrubbing advantage over another player.

## Decode once, publish progressively

A successful decode makes the source playable before spectrum and onset analysis finishes.
A valid cached waveform may appear even earlier. Later analysis failure does not invalidate
playable audio; decode failure is different and cannot be treated as an empty analysis.
Cancelling preparation prevents a superseded worker from delivering results, although an
in-progress decode or cache write can finish before the worker stops.

Decoding is for playback, not a lossless conversion of the source file: channel handling
and recoverable packet errors can omit information. Analysis may resample or mix to mono
without replacing the original-rate track used for playback.

## Identity and caches

The selected audio file and its load identity must both match before an automatic-timing
search reuses decoded samples. Reopening the same path creates a new load; path equality
cannot justify lending an older song's audio to the new search. Without a matching decode,
the timing host can decode its own source.

Waveform and onset caches are disposable accelerators under the project's `cache/` directory.
Only normal paths inside the project get cache entries. Stale, invalid or mismatched entries
are recomputed, and a cache read or write failure cannot make the source unplayable. Cache
fingerprints detect ordinary changes to audio bytes, not malicious tampering; unlike the
SHA-256 checks on downloaded tools and models in [Packaging](packaging.md), they are not a
security guarantee.

## Analysis used by the view

Waveforms use progressively coarser peaks so drawing need not scan every decoded sample.
Spectra are display levels, not calibrated loudness; apparent frame spacing does not promise
matching frequency resolution.
The frequency display reuses the existing FFT dependency rather than adding a spectrogram
crate solely for drawing.
Onsets identify candidate transients for aligning a grid, not proven musical beats; precision
on synthetic signals does not establish accuracy on mixed music. Analysis remains optional
for playback.

## Source time and playback time

The editor's playhead, seeks, loops and chart timing refer to seconds in the **original
audio**. A stretched stream has a different playback clock. The player converts between
those clocks rather than letting a speed change move the cursor or loop points in chart
time. Changing speed does not change note ticks or the timing map; the normal speed is
retained for restoration after alternate-speed playback.

Choosing the MIT-licensed, pure-Rust stretcher avoided the C++ build step and LGPL linking
question raised by evaluated alternatives. Streaming avoids rendering the whole song again
after a seek. The [stretch evaluation](research/topics/time-stretch.md) records the wait that
motivated streaming, along with throughput, seek, pitch and gain measurements.

Stretcher lookahead needs compensation to align source positions, but that compensation
does not remove output-device latency. Stretched playback may also be quieter: measured
level loss is recorded in that evaluation, but gain correction is not applied.

## Metronome and note ticks

Note heads and grid clicks are scheduled in source-audio time; only notes on shown layers
provide ticks. Music and the different click roles keep separate level controls. At changed
speed, clicks are mixed **after** the music is stretched, leaving their own pitch and duration
unchanged. This remains true when music itself is played without pitch preservation.

Embedded click assets are CC0. Their independent synthesis and regeneration are recorded in
`crates/charter-audio/assets/clicks/PROVENANCE.md` and
`crates/charter-audio/assets/hitsounds/PROVENANCE.md`. The output device opens on demand, so
loading or editing a song does not require one; a failed device initialization can be retried
on a later playback request.

<a id="implementation-and-tests"></a>

The playback and preparation code is under `crates/charter-app/src/`; audio DSP lives under
`crates/charter-audio/src/`. In-memory tests cover clocks, signal analysis and lifecycle,
not the device or operating system's latency. The
[audio-timing research](research/constraints/audio-timing-physics.md) records that limit.
