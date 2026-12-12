---
type: Editor Profile
title: Moonscraper
description: Unity-based Clone Hero chart editor with a flat tick-indexed data model and view-restoring undo.
resource: https://github.com/FireFox2000000/Moonscraper-Chart-Editor
tags: [editor, clone-hero, prior-art, data-model]
status: draft
sources:
  - id: moonscraper
    resource: https://github.com/FireFox2000000/Moonscraper-Chart-Editor
    title: Moonscraper Chart Editor
---

# Moonscraper

Profiled from the `FireFox2000000/Moonscraper-Chart-Editor` repository snapshot.[^moonscraper]
Built in Unity for Guitar Hero, Clone Hero and Rock Band; source builds targeted Unity
`2018.4.23f1` (an older bundled manual cited `5.5.5f1`).

## Features

Local and global views, waveform, BPM, time-signature, section and event tools, click-and-drag
notes and sustains, numeric snapping, open notes, preview, controller and keyboard playtest,
`.chart` saving, `.mid` export, resolution changes, and Clone Hero packaging.

## Data model

`SongObject` entries store absolute `uint tick` positions in sorted flat lists. Resolution is
configurable and defaults to the `.chart` convention, typically **192 ticks/beat**.

BPM values are stored as **BPM × 1000** in a `uint`. Each BPM change's resolved time is cached
through an iterative `UpdateBPMTimeValues()` pass.

Notes carry lane, sustain length, and flags including `Forced` and `Tap`. Same-tick notes are
linked into chords.

## Undo and clipboard

`CommandStack` pairs edit commands with camera and selection snapshots so undo restores both
document state and view state. Copy and paste compute relative tick bounds and shift ticks.

## Rendering

Timeline objects are pooled. Only the tick range between camera bounds is queried, via binary
search. During playback, notes behind the strikeline are hidden visually while remaining in the
document.

Related topics: [row resolution](../topics/row-resolution.md),
[undo model](../topics/undo-model.md),
[guitar format support](../topics/guitar-format-support.md).

[^moonscraper]: [Moonscraper Chart Editor](https://github.com/FireFox2000000/Moonscraper-Chart-Editor)
