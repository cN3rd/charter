---
type: Design Note
title: Editing and history
description: How charter-editor changes a song, as checked transactions with exact undo, merged steps, stable selection and layer identity, and tempo edits that keep their originals.
---

# Editing and history

`charter-editor` changes a song without drawing it. The [session](session.md) turns view actions
into calls on its `Song`, and the [format](format.md) defines the data those calls change. This
chapter describes what an edit is, how it is checked and undone, which steps merge, how
selection and layers keep their identity across edits, and how tempo edits move the notes.
[Layers](layers.md) describes the layer model and panel.

## Opening a song

`Song::open` reads bytes through the format's reader and the ruleset plugin's check.
`Song::new` takes a document already valid. Both then do the following:

- Give every chart without layers one layer, *Layer 0*: blue, shown and unlocked, holding every
  note. This is not an edit, so it adds no undo step and does not mark the song unsaved. The
  song is saved with that layer.
- Put the cursor on tick 0 of the first chart.
- Pick the 1/16 snap if the song's resolution holds it, or else the first of the snaps it holds.
  The session then applies the snap remembered in settings.

The snaps are ArrowVortex's ten: 1/4, 1/8, 1/12, 1/16, 1/24, 1/32, 1/48, 1/64, 1/96 and 1/192.
A snap is offered only if one step of it is a whole number of ticks at the song's resolution.

A song opens [read-only](rulesets.md#read-only-songs) when no loaded plugin matches its ruleset or
the matching plugin's `check` refuses it. Every edit is refused with "the song is read only", and
so are undo and redo, since each needs the plugin to check its result.

## Transactions

An edit is a list of operations, `Edit(Vec<Op>)`, applied and undone together. Each operation
holds both what it changes from and what it changes to, so the same payloads serve forward and
in reverse.

| Operation | Changes | Keeps for undo |
|---|---|---|
| `Insert`, `Remove` | One note in the open chart, at its sorted index | The note |
| `InsertMany`, `RemoveMany` | Several notes, sorted, in one pass without shifting the notes between them repeatedly | The notes and their indices |
| `Reshape` | Kinds and shapes of notes in place, leaving other fields and order alone | Each note's previous kind and shape, including any path a new shape drops |
| `Metadata` | The song's metadata | The old metadata |
| `Markers` | The song's markers | The old list |
| `Settings` | The song's text settings, or one chart's | The old map |
| `Objects` | Every object of one chart, whichever chart is open | The whole old list |
| `ObjectLayers` | Only layer assignments of notes, by index | Each note's old assignment |
| `RelabelObjects` | Every explicit use of one layer name in a chart | The old name |
| `Layers` | A chart's ordered layer rows | The old rows, and the layers' identities once known |
| `Timing` | The open chart's own timing, or the song's | The whole old timing |

`EditView` borrows an edit with a direction. Its inverse reads the same payloads in reverse
order with old and new swapped, without copying them, and undo applies it.

### Checking and rollback

Every edit, undo and redo passes the same gate:

1. `Storage::apply` takes the song's document out of its owner, so nothing can observe it
   half-edited.
2. The operations are applied in order. If one cannot apply, as when it names a missing chart,
   the operations already applied are rolled back and the edit is refused with "the song has no
   chart to edit".
3. The changed document is checked whole, against the format's validation and then the ruleset
   plugin's `check`. A batch moves no live note until the whole batch has passed.
4. Only then is the edit committed and the document returned to its owner.

While the change is pending, a guard holds it. If the check refuses the change, or the plugin's
check panics, the guard's `Drop` applies the inverse and puts the original document back. A
rollback that itself fails, or that leaves data the format rejects, panics instead of continuing
with a corrupted song. This is the transaction [the format](format.md) and
[rulesets](rulesets.md#read-only-songs) rely on.

Previews, such as checking whether a paste or a fitted timing would be accepted, run the same
check on a clone of the document and commit nothing. The code records a borrowed overlay as the
upgrade path if that clone becomes a measured bottleneck.

### Commit order

A successful edit commits in this order:

1. Apply and check the edit, as above.
2. Record the layer identities that the edit's `Layers` operations created.
3. Record the edit in history. This also follows the selection through notes the edit replaced
   and drops selected notes that are gone or no longer editable.

An edit that should leave new notes selected, such as a paste, sets the selection before it is
recorded.

## History

History is a list of stored steps and a count of how many are done. A step holds the chart
that was open when it was made, the cursor tick, a mark used for save tracking, and the edit.
History has no step limit.

- **Recording** a new step discards every undone step after it. If the saved step was among
  them, the song can no longer return to its saved state through undo, and it stays modified.
- **Undo** applies the newest done step's inverse through the same check, restores the layer
  identities and selection it changed, and returns to the step's chart and cursor.
- **Redo** reapplies the oldest undone step and returns to its chart and cursor.
- After either, a solo of a chart whose layers changed is forgotten, since the views it would
  restore may no longer apply. The active layer is kept if its layer still exists, found by
  identity rather than row.

The song is modified when the done count differs from the saved step. So undoing back to the
saved step makes it unmodified again. Restoring an autosave marks the song unsaved, whatever its
history.

### Revision and history mark

Two counters serve different purposes:

- The **revision** counts every change to the document: each edit, undo and redo, and each
  timing nudge whether or not it joins the step before. Two equal revisions of one song hold
  the same notes. Autosave uses it to tell whether a finished write is still current; see
  [Sessions](session.md#autosave-and-snapshots).
- The **history mark** names where undo and redo have left the song: the mark of the newest
  step in effect, or the opened state when none is. Unlike the step count, which a new edit
  after an undo takes over, no other state takes a mark. Artwork chosen but not yet saved
  follows it, so undoing the step that chose a picture parks the picture and redo brings it
  back.

A revision cannot be passed where a history mark is expected. A `compile_fail` doctest in
`history.rs` holds that distinction in the types.

### Steps that merge

Three rules fold several changes into one undo step.

1. **A stretch joins its placement.** `Edit::absorb` folds a `Reshape` of one note into the
   previous step when that step is a single `Insert` of the same note on the same chart. The
   stored insert takes the new kind and shape. So placing a tap and stretching it into a hold,
   as a held lane key does, undoes at once. If the placement step was the saved one, the song
   becomes modified.
2. **A lane-key chord is one step.** When the first lane key of a chord is pressed, the
   session remembers the history step it started from. When the chord finishes,
   `merge_since(step)` folds every step since then into one, if they are two or more and all on
   one chart. If the saved step falls inside the merged range, the saved state becomes
   unreachable. If it falls after, it moves with the merge. A chord finishes when all lane keys
   are released, or before any action other than a lane key press or release, an audio check,
   a timing-grid report or the end of a frame. A clipboard paste answered by the host also
   finishes it first.
3. **A run of timing nudges is one step.** A timing edit made through `retime_merged` is
   applied and checked first. It then joins the previous step if that step changed only the
   same timing (the open chart's own, or the song's), nothing was undone since, and the
   previous step is not the saved one. Joining replaces the stored new timing and keeps the
   stored old one, so the document is checked once and undo returns to the timing before the
   run.

### Refusals

An edit that cannot be made returns a `Refusal`, which the session shows as its message.

| Refusal | Message |
|---|---|
| `ReadOnly` | the song is read only |
| `NoChart` | the song has no chart to edit |
| `Document` | The format's validation error, as is |
| `Game` | The ruleset plugin's error, as is |
| `Crosses` | that would cross the anchor beside it |
| `OnlyTempo` | a song keeps at least one BPM change |
| `NotWhole` | that does not come out on whole ticks |
| `FirstTempo` | the first BPM change starts the song's tempo |
| `Occupied` | another note is already there |
| `OffTheChart` | that would move a note off the chart |
| `LayerHidden`, `LayerGhosted`, `LayerLocked` | Layer *name* is hidden, ghosted, or locked |
| `OnLayer` | A note on layer *name* is in the way |
| `LayerName` | Invalid layer name: *why* |
| `DuplicateLayerName` | A layer named *name* already exists |
| `NoSuchLayer` | There is no such layer |
| `NoFreeLayerName` | No name is left for a new layer |
| `LastLayer` | Cannot remove the last layer |

## Selection identity

The selection is a set of `NoteAt { tick, lane, kind }` values on the song: a note's start
tick, its first lane, and its kind. Including the kind keeps apart two notes a ruleset allows on
one lane and tick, such as a Tap Tap Revenge tap and a gesture. Two notes alike in all three are
not told apart. The format's [identifiers](format.md#identifiers) explain why notes carry no
unique id.

- Selecting replaces, adds to or subtracts from the selection (`Selecting::{Replace, Add,
  Subtract}`). A box takes notes starting in its tick range that cover a lane in its lane range.
  Select all takes every lane note of the chart. Every way of selecting takes only notes on
  editable layers: shown and unlocked.
- Opening another chart clears the selection.
- After every edit, undo and redo, the selection follows notes whose kind a `Reshape` changed,
  and drops notes that are gone or are no longer editable. Hiding, ghosting or locking a layer
  therefore deselects its notes.
- Edits that move or transform notes keep the moved notes selected.

## Note edits

Each of these is one step, refused whole if any part breaks a rule of the format or the game.

- **Toggle** places an instant note of a kind on a lane at a tick, or removes the object
  starting there.
- **Stretch** makes the tap or hold starting on a lane at a tick end at another tick: a hold
  when the end is later, a tap otherwise. Held lane keys stretch their notes as the cursor
  moves; see [Steps that merge](#steps-that-merge).
- **Resize** moves the end of each selected tap or hold, or those starting at the cursor when
  none is selected, one snap line later or earlier. A tap lengthens into a hold. A hold
  shortened to its own tick or before becomes a tap.
- **Move** shifts the selection by ticks and lanes, carrying each note's children and path. It
  is refused if a note would leave the chart, or land on a note that is not moving.
- **Quantize** moves every selected note to its nearest snap line, holds keeping their length.
- **Mirror** flips lane notes across the chart's lanes, so a note's distance from the left edge
  becomes its distance from the right; a note spanning several lanes keeps its width, and a note
  placed on a plane stays where it is.
- **Change** applies one of the plugin's [note changes](rulesets.md#note-changes) to the
  selection.
- **Delete** removes the selection.
- **Add taps** places a tap on each given lane and tick, skipping places where a note already
  starts, and selects what it added. Patterns use it.

### Copy, paste and duplicate

- **Copy** takes the selected notes with their ticks counted from the earliest one. The session
  keeps that list and also puts it on the system clipboard as JSON,
  `{"charter_notes": [...]}`.
- **Paste** places the notes at a tick on the active layer, as one step, and selects them. It
  leaves out notes whose lanes the chart does not have, and notes blocked by a note on the
  active layer, and says how many it placed. A note blocked by a note on another layer refuses
  the whole paste: "A note on layer *name* is in the way". One pasted note is an `Insert`, more
  are one `InsertMany`.
- **Duplicate** places a copy of the selection at the next snap line after its last end. Unlike
  paste, each copy keeps its note's layer, since it stays in the same chart.

## Layer identity

Each layer of each chart has a `LayerId`, kept beside the document in display order. Ids are
handed out in increasing order and never reused, so an id names one layer for the life of the
open song. Renaming keeps the id. The active layer and a remembered solo follow the id, not the
row, so moving or deleting other rows does not change which layer they mean.

A layer is editable when it is shown and unlocked. Notes on other layers cannot be selected or
changed, and new notes cannot go onto them: placing on a hidden, ghosted or locked active layer
is refused with its reason.

Layer edits that touch notes keep their operations small:

- **Renaming** is one `RelabelObjects` and one `Layers` operation, however many notes use the
  name.
- **Moving notes between layers** is one `ObjectLayers` operation of index and old and new name.
- The first layer edit on a chart whose notes have no layer field writes the default layer's
  name onto them as exact `None` to `Some` changes. A chart that somehow has no layer rows shows
  one implicit blue row named *Notes*; songs opened through `Song::new` always have rows.

The operations themselves are listed in [Layers](layers.md#editing).

## Tempo edits

Tempo edits go to the open chart's own timing if it has one, and to the song's otherwise. A song
keeps at least one BPM change, and the first one cannot be removed.

- **Set BPM** gives the BPM change in effect at the cursor a tempo. Setting a tempo at a tick
  with no anchor first inserts one there, at the anchor time nearest the tick's current time.
- **Add BPM change** starts one at the cursor with the tempo already in effect, so the tempo
  from there on can be set apart.
- **Remove BPM change** removes the one in effect at the cursor.
- **Move timing** moves every timing event at one tick to another, a BPM change and a meter at
  one tick moving as one point. It is refused if an event of a moving kind is already there.
- **Set offset** puts tick 0 at a time in the audio.
- **Replace timing** puts a whole timing, such as an import or a found timing, in place,
  offset included, as one step. Notes keep their ticks, so they move with the new tempo.

### Keeping notes in time or on beats

Setting a BPM keeps every anchor at its time in the audio. `KeepNotes` decides what happens to
the ticks between and after. The session sets it before each action from the setting *Keep
notes where they sound when a BPM changes*, on by default:

| Mode | Segment ends at an anchor | Segment runs to the end |
|---|---|---|
| `InTime` (default) | Timed ticks in the segment stretch by the tempo ratio, warps keep their length in ticks, pauses keep their seconds. The next anchor and everything after it move by the ticks the anchor moved. Notes keep their time in the audio. | The same stretch, to the end of the chart. |
| `OnBeats` | Ticks in the segment stay. The next anchor moves to the tick where its time now falls, found again up to 8 times as the pauses and warps before it change. Everything from it on moves by the same ticks, so later notes keep their audio. | Only the tempo changes. Every note keeps its tick and beat, and later ones sound at new times. |

Either way the edit moves the anchors after the segment and every timing event, warp ends
included, and refuses an anchor pushed onto or past the one before it ("that would cross the
anchor beside it"). It also moves the notes of every chart using the edited timing: only the
open chart when the timing is its own, and otherwise every chart without its own timing. The
song's markers move with the song's timing.

### Why tempo edits keep whole lists

A tempo edit's tick mapping rounds to whole ticks, so two ticks can land on one and applying the
reverse mapping does not give back the original. Undo therefore cannot recompute where notes
were. The edit keeps each affected chart's old objects and the song's old markers whole, in
`Objects` and `Markers` operations, beside the old and new timing. The same reasoning applies to
`Reshape`, which keeps the shape and path a new kind discards, so undo returns them exactly.

## Limits and open questions

- Notes alike in tick, first lane and kind cannot be told apart by the selection. A per-note
  identity is not planned while the format keeps notes as plain records.
- History has no size limit; a long session keeps every step in memory.
- Previews clone the document; see [Checking and rollback](#checking-and-rollback).
- Live recording and its timing rules are described in the [guide](guide/charting.md) and the
  [live recording research](research/topics/live-recording.md); this chapter covers only the
  steps recording creates.
