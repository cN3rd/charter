---
type: Design Topic
title: Musical position representation
description: Integer ticks versus floating-point measure coordinates for representing musical position.
tags: [topic, data-model, timing, open]
status: draft
---

# Musical position representation

Should musical position be stored as an integer tick/row coordinate or as a floating-point measure
coordinate?

## Observed

- [Tempora](../editors/tempora.md) ships a float `MeasurePosition` whose integer part is the
  measure and fractional part is the intra-measure position (`0.75` in 4/4 is the fourth
  quarter-note of measure 0). It converts to audio time via
  `(time - Offset) * MeasuresPerSecond + MeasurePosition`, and enforces monotonicity in both
  coordinates by rejecting edits that would cross a neighbour.
- StepMania, [ArrowVortex](../editors/arrowvortex.md) and [Moonscraper](../editors/moonscraper.md)
  all use integer rows or ticks instead.

## Current Charter behavior

Charter uses signed integer ticks (`Tick(i32)` with configurable `TicksPerBeat`, default `960`)
for musical positions, paired with exact six-decimal-place signed `Origin` seconds at sync anchors
(`Anchor { tick, seconds }`). See [Chart format](../../format.md),
[row resolution](row-resolution.md) and [sync anchors](sync-anchors.md).

## Options

- Integer ticks/rows with a canonical timing map
- Float measure positions, as Tempora uses
- Integer ticks with non-integer sync anchors at the audio boundary only (Charter's current
  choice, using fixed-scale decimal seconds rather than binary floats)

## Evidence and open questions

- **Observed vs inferred:** earlier research leaned toward integer coordinates (`BTreeMap<row,
  Segment>`) citing assumed float drift, round-trip precision and `.ssc` requirements. **No
  observed Tempora failure is recorded**, so the preference is **inferred** against an **observed**
  working float counter-example.
- **Provisional status:** integer ticks are implemented in format v1; revisit only if a future
  format requires continuous irrational beat positions that configurable integer `ticks_per_beat`
  cannot express cleanly.
