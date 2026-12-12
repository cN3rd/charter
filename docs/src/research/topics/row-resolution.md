---
type: Design Topic
title: Row resolution
description: Time-base resolution for the chart model, comparing StepMania's 48 rows/beat, .chart's 192 ticks/beat and Charter's configurable 960 ticks/beat.
tags: [topic, data-model, timing, open]
status: draft
---

# Row resolution

What discrete time base should the chart model use when target formats disagree on beat
subdivision?

## Observed

- StepMania stores per-track rows with `ROWS_PER_BEAT = 48`.
- `.chart` resolution is configurable and conventionally **192 ticks/beat**; Moonscraper stores
  absolute `uint tick` positions in sorted flat lists.
- Tempora avoids integer rows altogether and stores float measure positions.
- ArrowVortex offers snaps up to 192nd and accepts custom snaps from 4 through 192.

## Current Charter behavior

Charter's document format (`charter-document`) uses signed integer ticks (`Tick(i32)`) with a
per-song configurable `ticks_per_beat` (`TicksPerBeat(NonZeroU16)`), defaulting to **960
ticks/beat**. Because 960 is evenly divisible by 48 (StepMania), 192 (`.chart`), 64, 16, 12, 10,
5 and 3, standard binary, triplet, quintuplet and 192nd subdivisions represent exactly without
rounding. See [Chart format](../../format.md).

## Options and trade-offs

| Option | Consequence |
|---|---|
| 48 rows/beat | Matches StepMania exactly; cannot represent `.chart` ticks without loss |
| 192 ticks/beat | Matches `.chart` and divides cleanly by 48; drops quintuplet/decuplet exactness |
| Higher common multiple (e.g. 960 ticks/beat) | Holds 48, 192, triplets and quintuplets exactly; larger integers to bound against overflow |
| Rational offsets | Exact rational subdivisions; requires rational arithmetic and conversion rules |
| Floating-point offsets | Dense range; requires explicit equality and rounding policies |
| Integer rows plus an unquantized escape hatch | Holds both; forces two coordinate paths everywhere |

## Evidence and open questions

- **Observed:** StepMania (`48`) and `.chart` (`192`) constants, and their divisibility (`192 / 48 = 4`).
- **Historical note:** earlier research assumed `48` by inheritance from StepMania, while the
  Moonscraper study separately warned that `48` may be too coarse for dense or deliberately
  unquantized charts.
- **Unresolved:** whether a configurable integer tick grid (defaulting to 960 ticks/beat) is
  sufficient for deliberately unquantized charts (such as `.ttr2_track` seconds-based notes or
  dense experimental maps), or whether any future format needs sub-tick offsets.
