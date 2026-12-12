---
type: Design Topic
title: Selection and transforms
description: Selection predicates, clipboard modes, note addressing and pattern transforms.
tags: [topic, ux, editing, open]
status: draft
---

# Selection and transforms

Which selection predicates, clipboard modes and pattern transforms belong in Charter's core
editing surface?

## Observed

From [ArrowVortex](../editors/arrowvortex.md) source:

- **Selection:** by quantisation, by note type, by density, before/after cursor, cursor-to-cursor
  region, and box marquee (`Shift` adds, `Alt` subtracts, right-click clears).
- **Clipboard:** `Shift+Ctrl+V` pastes non-destructively. Both row-based copy and time-based copy
  (encoding notes against timing data and decoding at cursor time) exist. With nothing selected,
  copy captures the cursor timestamp and paste jumps to it.
- **Transforms:** horizontal mirror, vertical mirror, full mirror (using style-specific lane
  tables), expand (`2:1`, `3:2`, `4:3`), compress (`1:2`, `2:3`, `3:4`), and `Requantize`.
- **Conversions:** notes to/from mines, fakes and lifts; holds to/from rolls; holds to steps or
  mines; switch player; switch sides.
- **Absent from cited source:** no turn, shuffle, rotate or generic transpose appears in the cited
  menu source, despite common lore associating them with ArrowVortex.

## Current Charter behavior

Implemented in `charter-editor` and `charter-ui` (see [Editing](../../editing.md)):

- **Selection gestures:** click selects the note under the pointer; drag selects notes whose heads
  fall inside a box marquee; `Shift` adds (`Selecting::Add`), `Alt` subtracts
  (`Selecting::Subtract`), `Ctrl+A` selects all notes on shown, unlocked layers, and `Escape`
  clears selection.
- **Implemented operations:** delete, cut/copy/paste, duplicate, tick and lane moves, mirror,
  quantise, resize and plugin-defined note conversions — each validated and undoable.
- **Note addressing:** `NoteAt { tick, lane, kind }` (`crates/charter-editor/src/song/mod.rs`)
  addresses a note by starting tick, first lane **and `Kind`**. Including `kind` distinguishes
  coincident objects of different kinds (such as a Tap Tap Revenge tap and shake on the same tick
  and lane), though there is still no unique per-object ID if two objects ever share tick, first
  lane and kind. See [Chart format](../../format.md).

## Open questions

- Which predicate selections (by quantisation, note type, density, before/after cursor, region)
  should be added next
- Whether non-destructive paste and time-based copy (or empty-selection timestamp copy/paste)
  should be core clipboard modes
- Whether transforms expand to ratio scaling (`2:1`, `3:2`, `4:3`, `1:2`, `2:3`, `3:4`) or
  style-table vertical/full mirrors, and whether turn/shuffle/rotate are needed
- Whether stable object IDs are ever needed beyond `NoteAt { tick, lane, kind }`

## Evidence

ArrowVortex capabilities are **observed** from source. Earlier research ranked non-destructive
paste "very high-value" and horizontal mirror "the first parity transform" (**inferred**),
flagged `Requantize` as higher risk where timing changes interact with ticks, and warned not to
claim rotate/shuffle as ArrowVortex parity without community validation.
