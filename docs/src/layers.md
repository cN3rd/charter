---
type: Design Note
title: Layers
description: Layers within a chart, from the model to drawing, editing, playback and saving.
tags: [ui, layers, format]
status: stable
---

# Layers

A chart is built from parts that follow different things in the music: the kick, the snare, the
melody, a vocal line. Charting them together means judging every note against all the others at
once. Layers let each part be charted on its own, shown alone or over a faint copy of the rest,
and then put together into the one chart the game plays, as layers in an image editor are.

Quaver's editor has layers already: named, coloured, hidden or shown, with objects moved between
them and selected by layer, and notes tinted by their layer's colour while *View layers* is on
([Quaver's editor interface](https://quavergame.com/docs/skins/editorinterface)). Charter takes
that as the base and adds what charting several difficulties needs.

This chapter is the entry point for everything about layers. The file fields are specified in
[the format's Layers section](format.md#layers); how layer edits are recorded and undone, and why
a layer keeps its identity through renames and moves, is in
[Editing and history](editing.md#layer-identity).

## What a layer is

- **A layer belongs to one chart.** Each difficulty has its own, since an Easy chart thins the
  parts an Expert one has in full. Markers, metadata and samples are song-wide; timing can be
  shared or chart-specific.
- **Every note is on exactly one layer.** When charter opens a chart without layers, it gives it
  a shown, unlocked blue *Layer 0* holding every note. This is not an edit or an undo step.
- **The chart is all its layers together.** The format's rules, the ruleset plugin's checks,
  saving and export see one chart, the layers merged. So layers never let a chart hold what it
  could not hold without them: two notes of shared core kinds cannot start on the same tick in a
  common lane, even on different layers. Ruleset-defined kinds keep their game's overlap rules,
  such as a Tap Tap Revenge gesture sharing a tap's lane and tick. A conflicting placement is
  refused and names the other note's layer, even if it is hidden.
- **A layer has a name and a colour.** Names are unique within the chart. Colours come from a
  fixed palette of eight: red, orange, yellow, green, teal, blue, purple and pink. A new layer
  takes the first one no layer uses, and once all eight are used, they repeat in order.
- **The list runs top to bottom.** The first layer is the top row; *below* means the next one
  down.
- **A layer has a view and a lock.** Its view is shown, ghosted or hidden; its lock is on or off.
  A layer is **editable** when it is shown and unlocked. Only editable layers' notes can be
  selected or changed, and only an editable layer takes new notes.

## The layers panel

Layers are the selected chart's, so they sit in the song panel under the chart list, as the
chart's settings do. They fold away with the rest of the panel.

```text
| CHARTS                  |
|   Easy               4L |
| > Hard               4L |
|                         |
| LAYERS           [+][…] |
| [o] [ ] ■ Kick       52 |
| [o] [L] ■ Snare      31 |
|>[o] [ ] ■ Melody    118 |   <- active: new notes go here
| [~] [ ] ■ Vocals     64 |   <- ghosted
| [ ] [ ] ■ Fills       9 |   <- hidden
```

Each row is, left to right:

- **Visibility**: `[o]` shown, `[~]` ghosted, `[ ]` hidden. A click cycles through them in that
  order. Alt+click solos the layer (see [below](#solo)).
- **Lock**, `[L]`. A locked layer is drawn as usual, but its notes cannot be selected or changed.
  The unlocked icon stays visible without hovering; screen readers hear whether *Lock [name]* is
  on.
- **The colour swatch.** A click opens the palette.
- **The name.** A double-click renames it in place, and Enter or leaving the field applies the
  name. A refused name stays in the focused field for correction; Escape cancels.
- **Its note count.** Ctrl+click on the row, or *Select notes* in its menu, selects them all, as
  Ctrl+click on a layer's thumbnail selects its pixels in Photoshop. A layer that is not editable
  selects nothing.

The highlighted row is the **active layer**, where new notes go; a click on a row makes it
active. A row is dragged by its handle to reorder it. `[+]` makes a layer above the active one
and makes it active. `[…]`, and right-click on a row, hold the rest: rename, colour,
*Select notes*, *Merge down*, *Copy to chart ›* and delete.

On a [read-only song](rulesets.md#read-only-songs), choosing a row and *Select notes* still work,
but controls that change a layer or its saved view are disabled and say why on hover.

The status bar shows the active layer's swatch and name. A click there lists the chart's layers
to switch to.

### Solo

Alt+click on a row's visibility solos it: that layer is shown, every other shown layer is
ghosted, and layers already ghosted or hidden stay as they are. The views before the solo are
remembered for the chart. Alt+click on the same layer again puts them back.

A solo is an edit like any other view change. Changing a view by hand, reordering layers or
deleting one forgets the remembered views, so a later Alt+click solos afresh. The memory follows
the layer's [identity](editing.md#layer-identity), not its row, and is not saved.

## Drawing

- **Shown** layers draw normally. **Ghosted** layers draw at 35% strength (egui's
  `gamma_multiply(0.35)`) and cannot be selected or edited: a reference to chart against, like
  tracing paper. **Hidden** layers are not drawn.
- Notes keep the ruleset's own look, since colour often carries the game's meaning, such as
  StepMania's beat colours. When a chart has more than one layer, each note shows its layer's
  colour as a thin bar down its left edge. *View › Colour notes by layer*, off by default, tints
  the whole note instead, as Quaver's *View layers* does.
- A lower layer's notes are drawn first. Shared core kinds cannot start in the same lane and tick;
  the order matters where a ruleset permits its own kinds to overlap.
- The minimap follows the notefield: hidden notes disappear and ghosted notes draw faintly, while
  section lines and the visible-range box remain.

## Editing

- **Placing** a note, by lane key (stopped or playing), mouse or paste, puts it on the active
  layer. If the active layer is hidden, ghosted or locked, nothing is placed and the status bar
  says why.
- **Selecting** takes notes from editable layers only, so a marquee over a crowded stretch picks
  just the parts being worked on. Ctrl+A selects every such note.
- **Paste** puts notes on the active layer. **Duplicate** (Ctrl+D) keeps each note's layer,
  since it stays in the same chart.
- **Live entry** during playback puts lane-key notes on the active layer. A dedicated take-based
  workflow remains an [open question](research/topics/live-recording.md#open-questions).

Each of these layer operations is one edit, refused as a whole when the song is read-only or the
plugin rejects the result:

| Operation | Effect | Refused when |
|---|---|---|
| New layer | Inserts *Layer N*, the smallest unused N from 1, above the active row with the next colour, and makes it active | no free name remains |
| Rename | Renames the row and every note on it | the name is empty, longer than 64 characters, has leading or trailing whitespace or a control character, or is taken |
| Recolour | Sets the row's palette colour | — |
| Show, ghost, hide; lock | Sets the row's view or lock | — |
| Solo | As [above](#solo) | — |
| Reorder | Moves the row; notes stay on their named layer, and the active layer stays active | — |
| Move to layer | Moves the selected notes to the row, keeping their ticks and positions | the target is not editable |
| Merge down | Moves the row's notes into the row below and removes it | it is the last row |
| Delete | Removes the row and either deletes its notes or merges them down | it is the only row |
| Copy to chart | Copies the layer into another difficulty (below) | — |

- **Move to layer ›** is in the notefield's right-click menu; Alt+Shift+1 to 9 moves the
  selection to the layer at that row.
- **Delete** on a layer with notes asks first: *Delete N notes*, or *Merge them down* when there
  is a row below.
- **Copy to chart ›** copies a layer's name, colour, view, lock and notes into another
  difficulty. A name new there adds the layer at the bottom of that chart's list. When the target
  already has a layer of that name, the notes go onto it, and its colour, view and lock stay.
  Notes that would land on a note already there are left out, and the status bar counts them. A
  copy that would change nothing is not an edit.

Dropping a selection onto a layer's row is not built; *Move to layer ›* and Alt+Shift+1–9 do it.

## Playback

The note ticks sound for shown layers only, so soloing a layer lets it be heard alone against
the song. Ghosted and hidden layers play no ticks. The metronome is unaffected.

## Undo

Making, deleting, renaming, recolouring, reordering, merging and copying layers, and moving notes
between them, are edits, each one undo step that returns to its chart and cursor as any edit
does. So are showing, ghosting, hiding, locking and soloing a layer. They are kept in the song,
as Quaver keeps a layer hidden, so a song reopens as it was left; and because every change to the
file is one undo step, undo and *unsaved changes* agree.

The active layer and what a solo will put back are not saved: a song opens on its first layer,
with every view as saved. How each operation is recorded, such as a rename being one relabel
whatever the number of notes, is in [Editing and history](editing.md#layer-identity).

## In the file

Layers are two optional fields, specified in [the format's Layers section](format.md#layers) and
following its [grouping by value](format.md#design-decisions): a chart lists its layers by name,
and a note names its layer.

```json
"charts": [{
  "name": "Hard",
  "layers": [
    { "name": "Kick", "colour": "red" },
    { "name": "Melody", "colour": "blue", "view": "ghosted", "locked": true }
  ],
  "objects": [
    { "tick": 0, "position": { "lane": { "index": 0 } }, "kind": "tap", "shape": "instant",
      "layer": "Kick" }
  ]
}]
```

- A note without `layer` is on the first layer, so files without layers stay valid and readable
  by other tools. Charter gives such charts *Layer 0* when opening them, and saving then writes
  the layer and every note's layer. Reordering the layers never moves a note from one to another.
- Validation adds two cross-field rules: a note's named layer must be in its chart
  (`UnknownLayer`), and layer names must be unique (`DuplicateLayer`). A layer name must also be
  1–64 characters without leading or trailing whitespace or control characters.
- `view` and `locked` are left out when shown and unlocked.
- Plugins see a note's layer and may ignore it. A game export merges the layers, as no built-in
  game has them. [Export loss reporting](research/topics/export-loss-reporting.md) calls for
  reporting what is lost. Tap Tap Revenge, the only built-in ruleset that exports songs, reports
  dropped layer names, order, colours, visibility and locks, with the number of layers and charts
  affected; see [loss reports](rulesets.md#loss-reports). Keep the charter JSON to preserve them.

## Keys

| Key | Does |
|---|---|
| Ctrl+Shift+N | New layer above the active one |
| Alt+1 to 9 | Make the layer at that row active |
| Alt+Shift+1 to 9 | Move the selection to the layer at that row |
| Ctrl+Shift+Up, Ctrl+Shift+Down | Make the layer above or below active |
| Ctrl+E | Merge the active layer down |
| Ctrl+Shift+H | Hide the active layer, or show it when hidden |

## Open questions

These were open when layers were designed and remain undecided; the current behaviour is the
first answer in each.

1. **Per chart or per song?** Each chart has its own layers. Layers shared by every difficulty,
   *Kick* on Easy and Expert alike, would make parts easier to compare across difficulties, but a
   layer would then mean different notes on each.
2. **Alternative versions on one spot.** Layers obey the same overlap rules as the merged chart.
   Allowing otherwise conflicting notes, with only shown layers going into the chart, would let
   alternative versions of a passage sit on top of each other, at the cost of a chart that can be
   invalid while layers are hidden. Ruleset-permitted gesture overlaps already remain legal.
3. **Is the view saved?** Visibility and lock are kept in the song file, each change an undo
   step. They could live in charter's settings per song instead, keeping the file free of how one
   person looks at it, and out of undo.
4. **Where paste goes.** Paste goes onto the active layer. Keeping each note's layer where the
   target chart has one by that name would round-trip copies between difficulties better.
5. **Ticks for ghosted layers.** Ghosted layers are silent. Quietly ticking them would help hear
   the reference while charting against it.
