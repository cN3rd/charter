---
type: Editor Profile
title: Quaver
description: Open-source VSRG whose in-game editor treats live mapping, home-row bindings and scroll velocity as first-class.
resource: https://github.com/Quaver/Quaver
tags: [editor, quaver, prior-art, live-recording]
status: draft
sources:
  - id: quaver
    resource: https://github.com/Quaver/Quaver
    title: Quaver source
  - id: qua
    resource: https://raw.githubusercontent.com/Quaver/Quaver.API/master/Quaver.API/Maps/Qua.cs
    title: Qua.cs
  - id: input-mgr
    resource: https://raw.githubusercontent.com/Quaver/Quaver/develop/Quaver.Shared/Screens/Edit/Input/EditorInputManager.cs
    title: EditorInputManager.cs
---

# Quaver

Profiled from `Quaver/Quaver` and `Quaver/Quaver.API` source snapshots.[^quaver][^qua][^input-mgr]
Open-source C#/.NET 8 on MonoGame/XNA for Windows, macOS and Linux (distributed on Steam).

## Editing and timeline

Places, moves, removes, resizes, resnaps, reverses, flips and swaps lanes. Supports timing
points, scroll velocities, scroll-speed factors, timing groups, layers and bookmarks. Includes
timeline seek/zoom, waveform, spectrogram, automatic BPM/offset detection, mines, long notes,
per-object keysounds, and test play with mod selection via `F4`.

## Live mapping

Live mapping is a first-class workflow in `EditorInputManager.cs`: `EditorLiveMapping`, lane
actions `PlaceNoteAtLane1..10`, `EditorLiveMapOffset`, `EditorLiveMapSnap`, and long-note-on-hold
placement. While audio plays, live entry offsets `Track.Time` and snaps to the nearest tick before
placing.

- Input offset range in this prior art: **-200 to +200 ms**.
- Default lane bindings follow home-row layouts rather than top-row digits: 4K `D F J K`, 7K
  `S D F Space J K L`.

Related topics: [live recording](../topics/live-recording.md),
[input latency calibration](../topics/input-latency-calibration.md),
[shortcuts](../topics/shortcuts.md).

[^quaver]: [Quaver source](https://github.com/Quaver/Quaver)
[^qua]: [Qua.cs](https://raw.githubusercontent.com/Quaver/Quaver.API/master/Quaver.API/Maps/Qua.cs)
[^input-mgr]: [EditorInputManager.cs](https://raw.githubusercontent.com/Quaver/Quaver/develop/Quaver.Shared/Screens/Edit/Input/EditorInputManager.cs)
