---
type: Design Topic
title: Codec support
description: Default audio codecs enabled in symphonia, non-reviewed AAC patent risk, and external FFmpeg encoding for game exports.
tags: [topic, stack, audio, legal, open]
status: draft
---

# Codec support

Which audio codecs should Charter decode by default, given non-reviewed patent questions around
AAC and the formats existing chart packs actually ship?

## Observed

- `symphonia` (MPL-2.0, file-level weak copyleft) selects demuxers and decoders per Cargo feature.
- Surveyed editors sometimes accept narrower sets: [ArrowVortex](../editors/arrowvortex.md) takes
  Ogg Vorbis, MP3 and WAV directly and transcodes other input to Ogg via an external `oggenc2.exe`.
- Recorded non-reviewed patent posture: AAC is described as patent-encumbered in some
  jurisdictions; MP3 patents are described as largely expired (see
  [codec patents](../constraints/patents.md)).

## Current Charter behavior

- **Decoding (`symphonia-wrap`):** Charter currently enables lossless/royalty-free formats
  (FLAC, Vorbis, WAV, AIFF, CAF, PCM, ALAC) plus MP3 and **AAC/MP4 by default** in its
  `symphonia` Cargo features (Opus is not enabled). See [Audio and playback](../../audio.md).
- **Export audio (`ffmpeg`):** for targets requiring M4A, Charter probes the source codec and
  container rather than relying on its extension. AAC already in MP4 is copied; remuxing or
  encoding uses an optional external `ffmpeg` executable, not an in-process AAC encoder (see
  [Packaging](../../packaging.md#ffmpeg) and [licensing](../constraints/licensing.md)).

## Open decision

- Which decoders stay enabled by default in shipped builds
- Whether AAC moves behind an off-by-default Cargo feature pending legal review
- Whether unsupported audio inputs are rejected or transcoded via an external tool on import (as
  ArrowVortex does with `oggenc2.exe`)

## Evidence and technical caveats

- **Not legally reviewed:** patent status is **asserted** from prior notes; the spike to obtain
  legal guidance on default codecs and patent posture has never been run.
- **MP3 timing caveat:** independently of patents, MP3 encoder/decoder start delay shifts sample
  origins by tens of milliseconds across decoders (see
  [audio timing physics](../constraints/audio-timing-physics.md)).

Related: [codec patents](../constraints/patents.md), [Audio and playback](../../audio.md).
