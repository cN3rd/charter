---
type: Editor Profile
title: osu! beatmap editor
description: Stable and lazer beatmap editors, profiled for timing points, tap-tempo and waveform comparison.
resource: https://osu.ppy.sh/wiki/en/Client/Beatmap_editor
tags: [editor, osu, prior-art]
status: draft
sources:
  - id: osu-editor
    resource: https://osu.ppy.sh/wiki/en/Client/Beatmap_editor
    title: osu! beatmap editor
  - id: osu-timing
    resource: https://osu.ppy.sh/wiki/en/Client/Beatmap_editor/Timing
    title: osu! editor Timing
  - id: lazer
    resource: https://github.com/ppy/osu
    title: osu!lazer source
---

# osu! beatmap editor

Profiled from the osu! wiki documentation and `ppy/osu` (lazer) source snapshots.[^osu-editor][^osu-timing][^lazer]

## Stable

Organised into four tabs: Compose, Design, Timing and Song setup.

- **Compose:** timeline, beat-snap divisor, object selection and movement, transport, bookmarks,
  playback-rate controls (listed rates: 25%, 50%, 75%, 100%) and Test mode. osu!mania Compose
  provides Select, Circle/Note and Hold tools (holds placed by dragging), displaying note
  density, measure/beat/current-time lines and selection state.
- **Timing:** BPM, offset, moving placed notes with timing changes, slider velocity, tick rate,
  timing and control points, metronome, **tap-tempo via repeated `T` presses** to establish
  initial BPM and offset, and timing-point copy/paste.
- **Integrated checks and audio:** test mode, statistics, autoplay, AiMod problem checking,
  bookmarks, low-speed playback, and per-object and per-timing-point hitsounds.

## Lazer

Open-source C#/.NET on `osu-framework`, targeting desktop, Android and iOS. In the surveyed
snapshot, the mania editor provides Note and Hold tools, beat snapping, and `time|column`
selection parsing.

Shared editor capabilities observed in lazer: cut/copy/paste/clone, test gameplay, editor clock,
waveform timeline, beat-divisor controls, zoom and drag seeking, **waveform comparison for timing
alignment**, and undo/redo state tracking.

Because lazer is under continuous development, its exact feature set and mania parity change over
time and should be re-checked against upstream if treated as current.

[^osu-editor]: [osu! beatmap editor](https://osu.ppy.sh/wiki/en/Client/Beatmap_editor)
[^osu-timing]: [osu! editor Timing](https://osu.ppy.sh/wiki/en/Client/Beatmap_editor/Timing)
[^lazer]: [osu!lazer source](https://github.com/ppy/osu)
