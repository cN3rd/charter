---
type: Format
title: .osu
description: Human-readable sectioned osu! format using millisecond timing and inherited/uninherited control points.
resource: https://osu.ppy.sh/wiki/en/Client/File_formats/osu_%28file_format%29
tags: [format, osu]
status: draft
sources:
  - id: osu-format
    resource: https://osu.ppy.sh/wiki/en/Client/File_formats/osu_%28file_format%29
    title: osu! file format
---

# .osu

Profiled from the osu! file-format specification.[^osu-format]

## Structure

Text sections: `[General]`, `[Editor]`, `[Metadata]`, `[Difficulty]`, `[Events]`,
`[TimingPoints]`, `[Colours]` and `[HitObjects]`.

- `Mode: 3` denotes osu!mania. **Timing coordinates are milliseconds**, not rows or beats.
- Timing line syntax:

```text
time,beatLength,meter,sampleSet,sampleIndex,volume,uninherited,effects
```

- Uninherited points (`uninherited=1`, positive `beatLength`) set BPM (`60000 / beatLength`) and
  quarter-note meter. Inherited points (`uninherited=0`, negative `beatLength`) set slider/scroll
  velocity (`-100 / beatLength`), hitsounds, volume and effects.
- In mania, hit-object `x` selects the column and type bit `7` marks a hold.

<a id="expressiveness-and-current-charter-support"></a>

## Expressiveness and conversion limit

`.osu` natively represents taps, holds and its control-point model, not StepMania mines, rolls,
lifts, fakes or warps (see [format interoperability](interoperability.md)).

In particular, importing `.osu` timing into a chart cannot imply that the two formats' note
types or scroll semantics are interchangeable. For current import/export scope and loss reports
see [Ruleset plugins](../../rulesets.md).

[^osu-format]: [osu! file format](https://osu.ppy.sh/wiki/en/Client/File_formats/osu_%28file_format%29)
