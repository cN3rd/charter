---
type: Reference
title: Format interoperability
description: Structural incompatibilities, time-base mismatches and observed lossiness across chart formats.
tags: [format, interop, constraints]
status: draft
---

# Format interoperability

These are structural incompatibilities between formats, independent of implementation effort. No
converter can eliminate them without altering or dropping data.

## Structural mismatches

- **`.osu` mania vs `.ssc`:** `.osu` mania models taps, holds and inherited/uninherited control
  points, not StepMania mines, rolls, lifts, fakes or warps. Converting `.ssc` to `.osu` is
  necessarily lossy across those dimensions.
- **`.ssc` expressiveness:** `.ssc` carries delays, warps, speeds, scrolls, fakes, labels,
  attacks and per-chart timing that simpler targets cannot hold.
- **`.qua` converters:** Quaver's `.qua`-first model and its format converters do not establish
  full round-trip fidelity.
- **No single equivalent data model:** StepMania row/note types, osu!mania millisecond timing,
  Quaver scroll velocity and timing groups, guitar-family events, Tap Tap Revenge theme-defined
  keys and Malody beat/effect arrays do not map bijectively onto one another.
- **Monotonic sync models vs warps:** Tempora requires positive `MeasuresPerSecond`, so its model
  cannot represent warps or negative-BPM, non-bijective timing.
- **Non-invertible timing:** warps collapse tick spans to one audio time, while stops and delays
  advance audio without advancing ticks. Time-to-tick lookup needs an explicit policy for these
  cases (see [audio timing physics](../constraints/audio-timing-physics.md)); anchors and meter
  changes alone do not introduce them.

## Demonstrated lossiness in shipped tools

- [ArrowVortex](https://github.com/uvcat7/ArrowVortex)'s `.sm` loader ignores keysounds while its
  saver can still emit `#KEYSOUNDS`, losing data silently on a same-format round trip.
- [Tempora](https://github.com/teamkongehund/Tempora)'s `.osu` export removes no-op points, inserts
  downbeat points, resets unsupported signatures and adjusts BPMs without reporting those
  changes to the user.

These failures motivate explicit conversion-loss reporting rather than an assumed lossless round
trip; see the [loss-report contract](../../rulesets.md#loss-reports).

## Time bases across formats

| Format | Time base |
|---|---|
| Charter `.json` | integer ticks with audio-time anchors (see [Chart format](../../format.md)) |
| `.sm` / `.ssc` | rows, `ROWS_PER_BEAT = 48` |
| `.chart` | ticks, conventionally `192`/beat |
| `.osu` | milliseconds |
| `.qua` | milliseconds with scroll-velocity timing groups |
| `.mc` | beats, with optional `endbeat` |
| `.tmpr` | seconds paired with float measure positions |
| `.ttr2_track` | seconds (authoritative playback time) plus quarter-note times |

The mismatch between 48 rows/beat and 192 ticks/beat motivates a grid able to represent both
without rounding; see [Charter's time-base rationale](../../format.md#time-base).
