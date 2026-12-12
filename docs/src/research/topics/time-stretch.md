---
type: Evaluation
title: Time-stretch evaluation
description: Recorded throughput, seek latency, pitch, gain and batch-render cost from the streaming-stretcher evaluation.
tags: [evaluation, dsp, audio]
status: draft
---

# Time-stretch evaluation

The earlier `timestretch` evaluation compared streaming playback with whole-song batch rendering.
The associated survey listed version `0.15.0`; the measurement record does not pin a build.
The [audio chapter](../../audio.md#source-time-and-playback-time) owns the choice and clock
constraints; [Listening](../../guide/listening.md#speed) covers current controls.

## Recorded measurements

Measured on one 4-minute track in a release build, not a cross-machine performance guarantee
or a fresh measurement of the current release:

- Throughput: `4.5×` real time at `2×` speed, `35×` real time at `0.25×` speed.
- Seek latency: engine rebuild in `~1 ms`, first audio chunk within `10 ms`.
- Pitch and gain: a `440 Hz` tone at `0.5×` stayed at `440 Hz`; stretched output ran `0.6` to
  `2.3 dB` quieter than the unstretched source.
- Batch comparison: `timestretch`'s batch `stretch` took `29 s` for the whole 4-minute track,
  which motivated streaming over offline rendering.

## Limits

This was not a comparative listening test against another stretcher. A single-tone pitch
check does not establish perceptual quality on dense music, and the reported seek time is not
end-to-end device latency. Hardware and a reproducible benchmark setup were not recorded here.
