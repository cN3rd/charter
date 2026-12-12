---
type: Design Topic
title: Sync workstation
description: Whether manual audio sync gets a dedicated multi-row view beside the notefield or lives in dialogs over the chart view.
tags: [topic, ux, sync, open]
status: draft
---

# Sync workstation

Should manual audio sync live in dialogs over the vertical notefield, or in a dedicated stacked-row
view optimised for comparing measures against audio?

## Observed

- **[Tempora](../editors/tempora.md)** is an entire standalone application for sync alone: one
  measure per waveform row with adjustable row count, row offset and overlap, drawing waveform and
  spectrogram per segment. Interactions include click-to-anchor, drag for music position,
  `Ctrl`-drag for audio offset, `Shift`-drag for BPM, right-click local playback, and a metronome
  following grid division.
- **[ArrowVortex](../editors/arrowvortex.md)** keeps sync inside the chart editor via Adjust Sync
  and Adjust Tempo dialogs plus a visual-sync command shifting a row to a target time.
- **[osu!lazer](../editors/osu.md)** offers waveform comparison for timing alignment within its
  editor.

## Current Charter behavior

Charter implements the **optional stacked-row view within the same editor** (`charter-timing`,
hosted by `charter-ui`):

- Opens alongside the notefield and switches between **Time** (fixed seconds per row, grid moves)
  and **Bars** (measures per row, audio moves) layouts.
- Edits the chart's native [sync anchors](sync-anchors.md) and tail tempo directly, with grid and
  onset snapping, anchor dragging, keyboard nudges (see [timing nudges](timing-nudges.md)),
  onset-fit preview, tempo doubling/halving, issue navigation, looping and metronome audition.

For controls and workflow details, see [Timing](../../guide/timing.md) and [UI](../../ui.md).

## Options compared

- Dialogs over the charting view (ArrowVortex)
- Separate standalone sync tool (Tempora)
- Stacked-row timing window inside the editor (Charter's current implementation)

## Evidence and open questions

Tempora demonstrates that manual sync is substantial work (**observed**). Treating it as a
dedicated workstation view inside a charting editor is **inferred** — there is no comparative
usability data proving a separate window beats inline notefield sync tools for every workflow.
Remaining UI questions include whether spectrogram strips and inline visual-sync actions should
also appear in the timing window or main notefield.
