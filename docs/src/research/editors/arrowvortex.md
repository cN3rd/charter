---
type: Editor Profile
title: ArrowVortex
description: Windows StepMania/ITG simfile editor profiled from the open-source 2025 continuation.
resource: https://arrowvortex.ddrnl.com/overview.html
tags: [editor, stepmania, prior-art]
status: draft
sources:
  - id: av-overview
    resource: https://arrowvortex.ddrnl.com/overview.html
    title: ArrowVortex overview
  - id: av-readme
    resource: https://raw.githubusercontent.com/uvcat7/ArrowVortex/beta/README.md
    title: ArrowVortex README
  - id: av-src
    resource: https://github.com/uvcat7/ArrowVortex
    title: ArrowVortex source
---

# ArrowVortex

Profiled from the overview documentation and the `uvcat7/ArrowVortex` open-source 2025
continuation.[^av-overview][^av-readme][^av-src]

## Stack and platform

C++ on OpenGL and SDL3, vcpkg-managed, depending on `freetype`, `iir1`, `aubio`, `ffmpeg`,
`libmad`, `libogg` and `libvorbis`. Windows only in the surveyed source.

## Formats and styles

Loads and saves `.sm`, `.ssc`, `.osu` and `.osz`; loads `.dwi` (no saver found in the surveyed
source). Audio decoding covers Ogg Vorbis, MP3 and WAV; Ogg conversion shells out to an external
`oggenc2.exe`.

Supported styles: dance single, double, couple, routine and solo; pump single, halfdouble, double
and couple.

The `.sm` loader warns that keysounds are unsupported and ignored, while the saver can still emit
`#KEYSOUNDS` — making a same-format round trip lossy.

## Note model

`NOTE_STEP_OR_HOLD`, `NOTE_ROLL`, mines, fakes and lifts. A `NOTE_STEP_OR_HOLD` with
`endrow == row` is a tap; `endrow > row` is a hold.

## Entry and snaps

Digits `1`–`0` map to columns 0–9; Alt offsets into the second side for doubles. Holding a column
key while moving the cursor grows a ghost note, committed on release. Shift plus a digit places a
mine. With auto-jump enabled, key release advances the cursor to the next snap.

Built-in snaps: 4th, 8th, 12th, 16th, 24th, 32nd, 48th, 64th, 96th, 192nd, none and custom.
Custom snaps accept 4 through 192 and regularise to built-ins where possible.

## Selection, clipboard and transforms

- **Selection:** by quantisation, by note type, by density, before or after cursor,
  cursor-to-cursor region, and box marquee (Shift adds, Alt subtracts, right-click clears).
- **Clipboard:** cut, copy, paste and delete on `Ctrl+X/C/V`; `Shift+Ctrl+V` pastes
  non-destructively. Supports both row-based and time-based copy ("Enable time-based copy" encodes
  notes against timing data and decodes at cursor time). With nothing selected, copy captures the
  cursor timestamp and paste jumps to it.
- **Conversions:** notes to/from mines, fakes and lifts; fakes and lifts to notes; holds to/from
  rolls; holds to steps or mines; switch player; switch sides.
- **Transforms:** horizontal mirror, vertical mirror, full mirror (using style-specific lane
  tables), expand `2:1`, `3:2`, `4:3`, compress `1:2`, `2:3`, `3:4`, and `Requantize`. No turn,
  shuffle, rotate or generic transpose action appeared in the cited menu source.

## Sync, tempo and detection

- `Adjust Sync`: music offset from `-100` to `100` s at `0.001` s resolution, initial BPM, tweak
  buttons, and four controls shifting the first beat by half or one beat.
- `Adjust Tempo`: BPM changes, halve/double BPM, stops, and region-to-stop conversion. SM5
  controls cover delays, warps, time signatures, tick counts, combo multipliers, speeds, scrolls,
  labels and attacks.
- Visual sync anchors on the cursor or receptors and moves a row to a target time by adjusting
  offset or BPM boundaries.
- **Automatic BPM/offset detection:** analyses a selected region or the first 600 s, lists
  candidates with normalised fitness, and requires the user to apply one. Onsets come from
  aubio's `complex` detector (256 window, 1024 buffer; GPL-3.0, see
  [licensing](../constraints/licensing.md)). BPM candidates span 89–205; source comments report
  the correct BPM within the top three on 300 test cases.
- **Stream generator:** takes a region, spacing, maximum single and paired column repetition,
  difficulty and starting foot.

## View and history

Waveform display with colour schemes, luminance, shape, anti-aliasing, high- and low-pass
filtering, and a filter overlay. Playback speed clamps to 10%–400%; Space toggles playback.
Minimap offers Notes and Density modes. Navigation covers zoom, snap and continuous scrolling,
reverse scroll, C-mod (time-based) and X-mod (row-based) views, and jumps to beat, measure,
stream start/end, selection start/end, and chart start/end.

Undo and redo use a `History` system with chained multi-object operations and no cited depth
limit. Delete removes selected notes and tempo boxes atomically.

Related topics: [beat detection](../topics/beat-detection.md),
[note entry](../topics/note-entry.md),
[selection and transforms](../topics/selection-and-transforms.md),
[shortcuts](../topics/shortcuts.md).

[^av-overview]: [ArrowVortex overview](https://arrowvortex.ddrnl.com/overview.html)
[^av-readme]: [ArrowVortex README](https://raw.githubusercontent.com/uvcat7/ArrowVortex/beta/README.md)
[^av-src]: [ArrowVortex source](https://github.com/uvcat7/ArrowVortex)
