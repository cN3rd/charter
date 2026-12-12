---
type: Design Topic
title: Meter changes
description: How downstream anchors, beats and measure numbering behave when a time signature changes mid-song.
tags: [topic, timing, data-model, open]
status: draft
---

# Meter changes

When an author inserts or edits a time signature mid-song, what happens to downstream beats,
measure numbers and audio anchors?

## Observed

- [Tempora](../editors/tempora.md) stores time signatures as separate `TimeSignaturePoint` data
  keyed by measure (default `4/4`) and looks up the latest point at or before a queried measure.
  **A meter change shifts downstream timing-point musical positions to preserve BPM and beat
  count.**
- [`.ssc`](../formats/ssc.md) carries `#TIMESIGNATURES` as first-class timing data.
- [Editor on Fire](../editors/editor-on-fire.md) relies on anchors specifically for
  denominator-changing time signatures.

## Current Charter behavior

`charter-document` stores `TimingKind::TimeSignature(TimeSignature)` as a timing event at a tick,
and `grid.rs` resets measure numbering/boundaries at that tick (see [Chart format](../../format.md)).
Because anchors are keyed by tick rather than measure number, adding or editing a time signature
event leaves downstream ticks, BPMs and audio offsets intact while changing measure boundaries
from that tick onward — i.e. the format itself can represent all three editing policies below.

## Policy trade-off

When editing an existing meter change, one of three invariants must give:

| Policy | Preserved | Changed |
|---|---|---|
| Preserve measure labels | Measure numbering downstream | Beat count and audio alignment |
| Preserve beat count | Musical duration and BPM (Tempora's choice; Charter's natural tick-based behaviour) | Downstream measure numbering |
| Preserve audio offsets while rewriting beats | Wall-clock positions | Musical position of later anchors |

## Evidence and open questions

- **Observed:** Tempora's beat-count-preserving behaviour and `.ssc`/EOF representations.
- **Unresolved:** whether Charter's editing UI should offer explicit policy choices (for example,
  shifting downstream notes/anchors to keep measure alignment when inserting a partial bar) beyond
  the tick-preserving default.
