---
type: Decision
title: Sync anchors
description: Whether audio-to-music anchors persist as native timing data or act as ephemeral handles over BPM segments.
tags: [topic, data-model, sync, timing]
status: draft
---

# Sync anchors

Should audio-to-music anchors persist as the native tempo representation, or act as temporary UI
handles over stored BPM segments?

## Observed

- [Tempora](../editors/tempora.md) stores anchors natively: `TimingPoint` pairs an audio `Offset`
  in seconds with a musical `MeasurePosition`, and [`.tmpr`](../formats/tmpr.md) persists that
  mapping directly. Segment tempo is **derived** between neighbouring anchors (`MPS = dMeasure /
  dOffset`).
- StepMania-family formats invert this: they store BPM segments and stops, with the anchor
  relationship implicit in `#OFFSET`.

## Current Charter behavior

Charter format v1 stores anchors natively in `Timing` (`charter-document`): sorted, monotonic
`Anchor { tick, seconds }` pairs (six-decimal-place signed `Origin`) plus a tail `tempo: Bpm` after
the final anchor. Segment tempos are derived between neighbouring anchors so authored sync times
stay exact without cumulative BPM rounding drift.

Implemented rules and editing semantics (`charter-document`, `charter-editor`):

- Stops and delays inside a segment keep StepMania timing semantics and shorten the time available
  to that segment's beats.
- Anchors may not fall inside warped tick spans.
- Editing a segment's BPM (`charter-editor/src/song/tempo.rs`) holds anchor seconds fixed and
  shifts downstream anchor ticks to fit the new tempo. By default notes keep their audio times
  (`KeepNotes::InTime`); the editor can switch to keeping notes on their beats within the edited
  segment (`KeepNotes::OnBeats`). Editing the tail updates `tempo`.

See [Chart format](../../format.md) and [Editing](../../editing.md) for the exact contracts.

## Evidence and open questions

- **Observed:** Tempora demonstrates that anchor-derived tempo works well for pure sync workflows.
- **Unresolved:** how anchor-derived timing behaves under heavy [`.ssc`](../formats/ssc.md)
  gimmick editing (dense warps, stops, delays and per-chart timing edits combined) has not yet
  been stress-tested in practice.