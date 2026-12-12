---
type: Decision
title: Time stretch
description: Pitch-preserving slowed playback using pure-Rust timestretch with chained WideKeylock stages and lead calibration.
tags: [topic, stack, dsp, audio]
status: draft
---

# Time stretch

How should Charter slow audio down for reading and verifying dense passages without distorting
pitch or breaking playhead alignment?

## Observed

Playback-rate control is universal across editors; pitch preservation is not always documented:

- **[ArrowVortex](../editors/arrowvortex.md):** clamps playback speed to `10%`–`400%`.
- **[osu!stable](../editors/osu.md):** offers `25%`, `50%`, `75%`, `100%`.
- **[Editor on Fire](../editors/editor-on-fire.md):** steps by `10%` or `25%` with `Ctrl`.
- **`kira`:** supports playback-rate changes directly (pitch follows speed).

## Candidates evaluated

| Option | Licence | Cost |
|---|---|---|
| `signalsmith-stretch 0.1.3` | MIT crate and C++ library | FFI plus a C++ `cc` build step |
| `soundtouch` / `soundtouch-sys` | bindings MIT-ish, core LGPL-2.1 | LGPL makes dynamic linking the cleaner route |
| `rubato` | MIT | Resampling only; pitch shifts with rate |
| Offline batch render | n/a | Wait latency on play/seek instead of streaming CPU |
| **`timestretch 0.15.0`** | MIT | Pure Rust, `forbid(unsafe_code)`, on `rustfft`; keylock `0.25×`–`2×` |

The initial survey predated `timestretch`; adding it eliminated the C++/FFI build risk.

## Current Charter behavior (decided)

Charter adopted pure-Rust `timestretch = "0.15"` inside `charter-app` (see
[Audio and playback](../../audio.md) for clock conversion, lead compensation and click mixing):

- **Pitch-preserving range (`0.1×`–`2.0×`):** when Keep pitch is enabled within `0.1×`–`2.0×`
  (excluding `1.0×`), audio streams through `timestretch`'s real-time `WideKeylock` profile
  (chaining stages below `0.5×`) inside a `kira` streaming decoder, with clicks mixed after
  stretching and stretcher lookahead compensated via a cached calibration click.
- **Pitch-follows-speed paths (`player.rs`):** when Keep pitch is off or speed exceeds `2.0×` (up
  to `4.0×`), Charter uses `timestretch`'s `Tape` stream **only when clicks are active** at non-1×
  speed (so clicks keep their own speed and pitch after the song is stretched). Otherwise — at
  normal speed, or at non-1× speed without pitch lock and without clicks — playback uses Kira's
  plain static sound with `playback_rate`.

## Recorded evaluation measurements and historical note

The numbers below are **recorded historical measurements from the earlier `timestretch` evaluation
pass** on one 4-minute release-build track — not fresh measurements of this rewrite and not a
cross-machine performance guarantee:

- Throughput: `4.5×` real time at `2×` speed, `35×` real time at `0.25×` speed.
- Seek latency: engine rebuild in `~1 ms`, first audio chunk within `10 ms`.
- Pitch and gain: a `440 Hz` tone at `0.5×` stayed at `440 Hz`; stretched output ran `0.6` to
  `2.3 dB` quieter than the unstretched source.
- Batch comparison: `timestretch`'s batch `stretch` took `29 s` for the whole 4-minute track,
  which motivated streaming over offline rendering.

Earlier research called `signalsmith-stretch` the "best route" over SoundTouch (licences
**observed**, quality **asserted**) and left its cross-platform `cc` build spike unrun. Choosing
pure-Rust `timestretch` avoids that FFI/packaging cost (see
[toolchain and packaging](../constraints/toolchain-and-packaging.md)). Whether to add gain
compensation for the recorded `0.6`–`2.3 dB` level drop remains an open polish question.
