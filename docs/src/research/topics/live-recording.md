---
type: Design Topic
title: Live recording
description: Real-time note capture by tapping along to playback — shipped snapped playback entry versus unimplemented armed/raw-take recording workflows.
tags: [topic, ux, input, recording, open]
status: draft
---

# Live recording

How far should Charter extend real-time note capture during playback beyond basic snapped lane
entry — and how should quantisation, hold thresholds, count-ins and undo behave?

## Observed

Three surveyed tools capture note input during playback:

- **[StepMania](../editors/stepmania.md):** separates `Edit`, `Play`, `Record` and `RecordPaused`
  contexts, with record-from-cursor and record-selection bindings.
- **[Quaver](../editors/quaver.md):** treats live mapping as first-class (`EditorLiveMapping`,
  `EditorLiveMapOffset`, `EditorLiveMapSnap`, long-note-on-hold). During playback it offsets
  `Track.Time` and snaps to the nearest tick before placing, with an input offset range of `-200`
  to `+200` ms.
- **[Editor on Fire](../editors/editor-on-fire.md):** supports real-time Guitar Tap/Strum
  recording.

No surveyed editor is documented as shipping the full feature combination outlined below.

## Current Charter behavior

Basic snapped lane entry **during playback** is already implemented (`charter-session`,
`charter-editor`; see [Charting](../../guide/charting.md) and [Editing](../../editing.md)):

- Pressing lane keys while playing places taps on the active snap line nearest the playhead after
  subtracting calibrated input latency (see
  [input latency calibration](input-latency-calibration.md)).
- After `200 ms` of source-audio progress, a held lane key can grow its tap into a hold on the
  snap grid until key release. This is not a fixed wall-clock timeout: its real duration varies
  with playback rate.
- Simultaneous keys merge as chords; auto-jump does not step the cursor while playback is running.

Dedicated **recording sessions** (armed/record mode, armed lanes, count-in, raw unquantised
capture, overdub vs replace, looped passes / layered takes, and whole-pass single-undo commits)
are **not implemented**.

## Open questions

### Priority

Whether a full recording workflow beyond direct playback-time lane entry is needed, and when.

### Quantisation default

Keep quantise-on-place (Charter's current playback-time entry and Quaver's default), capture raw
timestamps, or capture raw then quantise as a reviewable second step. Raw capture is the only
mode that preserves the performance for requantising at a different snap later.

### Hold threshold

Whether that source-time threshold should be configurable — or paused-mode cursor-stretch
should remain the primary hold mechanic — is open.

### Session shape

Lead-in (0, 1 or 2 measures, or seconds-based count-in), armed lanes, overdub versus replace,
loop passes and layered takes.

### Undo granularity

Whether a whole recording pass should commit as one undo transaction instead of per-chord steps;
see [undo model](undo-model.md).

## Evidence

The individual capabilities are **observed** across StepMania, Quaver and EOF. Combining
countdown, raw takes, take layering, armed lanes, hold thresholds, lane replacement and
one-command take undo into a single workflow is **asserted** (proposed in earlier research without
a single shipped precedent).

Also unresolved: capture behaviour across stops and warps, where audio-time-to-tick mapping is
not invertible (see [audio timing physics](../constraints/audio-timing-physics.md)).
