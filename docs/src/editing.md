---
type: Design Note
title: Editing and history
description: Checked edits, exact undo, selection and layer identity, and the consequences of tempo changes.
---

# Editing and history

The editor changes a song without drawing it. The [format](format.md) defines the document,
the [ruleset plugin](rulesets.md) decides which edits are allowed, and the
[session](session.md) coordinates the surrounding activities. This chapter covers the
constraints that make edits reversible and keep the result valid.

## Opening a song

An older chart with no layers is given a default layer containing its notes. Opening it does
not add an undo step or mark it modified, although a later save writes that layer. Snaps are
available only where their spacing is a whole number of the song's ticks.

A song whose ruleset has no loaded plugin, or whose matching plugin refuses it, opens
[read-only](rulesets.md#read-only-songs). Editing, undo and redo are all refused: each would
need the plugin to check the resulting song.

## Transactions

An edit is one checked change, even when it affects several notes or charts. The live song
does not expose intermediate results; undo and redo pass through the same gate as a new edit.
Changes retain their originals rather than relying on an inverse computation where that
would lose information.

### Checking and rollback

The result must pass the format's validation and the ruleset plugin's check before it is
accepted. If an operation cannot apply, a check refuses the result, or a plugin check panics,
the previous document is restored. A rollback that cannot restore a valid document fails
loudly rather than leaving a corrupted song available for further editing. Previews run the
same checks without committing a change.

<a id="refusals"></a>

Failures are atomic: a missing chart, an occupied move destination, an uneditable layer or a
format/plugin refusal does not leave part of a batch behind. This also applies when replaying
history, not just when placing a note.

<a id="commit-order"></a>

Only an accepted edit enters history. Selection follows notes an edit reshapes or moves and
drops notes that disappeared or became uneditable; a rejected edit does not become an undo
step.

## History

Undo restores the previous document and editing context; redo replays the same checked change.
Undoing to the saved step makes a song unmodified again. Recording after an undo discards the
abandoned redo branch, so a saved step on that branch is no longer reachable through history.
Restoring an autosave is different: that song is marked unsaved regardless of its prior
history.

### Revision and history mark

Recovery freshness and undo identity are different questions. A document revision changes
on edits, undo and redo, even if the user returns to a state previously seen; it lets recovery
reject an acknowledgement for data that is no longer current. A history mark identifies the
position reached through undo and redo without being reused when a branch is replaced.
Unsaved artwork follows that position: undo can park an artwork choice and redo can bring it
back. See [Autosave and snapshots](session.md#autosave-and-snapshots).

### Steps that merge

Related gestures remain a single undo step: stretching a note just placed, completing a
lane-key chord, or making consecutive nudges of the same timing. A run of nudges keeps the
timing from before the run for undo, but does not merge across a saved step. Merging must not
silently preserve a saved state that can no longer be reached.

## Selection identity

Notes have no unique ID in the [format](format.md#identifiers). Selection follows observable
note properties through edits, but cannot distinguish notes identical by those properties.
Removing a note or making its layer uneditable drops it from selection; opening another chart
clears selection. Only notes on shown, unlocked layers can be selected or edited.

<a id="note-edits"></a>

Moving, transforming and deleting notes are checked as whole edits. An invalid destination
does not move the valid portion of a selection; the plugin remains the authority on which
note shapes and combinations are allowed.

### Copy, paste and duplicate

Pasting targets the active layer; duplicating within a chart retains the original layer
ownership. A conflict with another layer must not quietly edit that layer's notes.
For placement policy see `crates/charter-editor/src/song/` and the
[charting guide](guide/charting.md); the system clipboard contract is in
[Clipboard](session.md#clipboard).

## Layer identity

Rows can move or be renamed without changing which layer is active or soloed: those choices
follow a layer identity, not its displayed position or name. An identity is not reused during
the open song's lifetime. Hiding, ghosting or locking a layer prevents editing its notes;
new notes cannot be placed on such an active layer. [Layers](layers.md#editing) covers the
layer operations and panel.

## Tempo edits

A chart's own timing takes precedence over shared song timing. Editing shared timing affects
every chart using it and moves the song's markers; editing one chart's timing does not retime
the others. At least one anchor must remain, and an anchor cannot be moved across its
neighbour. Replacing a whole timing, including one found by an external tracker, keeps note
ticks rather than trying to preserve their audio positions; it is one undoable edit.

### Keeping notes in time or on beats

When a BPM changes, the setting *Keep notes where they sound when a BPM changes* determines
whether notes in the affected span follow their audio times or keep their beats. Keeping
audio time is the default: ticks shift with the changed tempo, while a warp keeps its tick
length and a pause keeps its duration in seconds. Keeping beats leaves ticks in that span
in place; where a later anchor bounds the span, it moves to the tick of its preserved audio
time and later material follows. In an unbounded final span, keeping beats changes when
those notes sound. Neither choice permits anchors to cross.

### Why tempo edits keep whole lists

A tempo edit maps positions back to whole ticks. That rounding can send distinct ticks to
one tick, so reversing the mapping cannot reconstruct the old notes. Undo retains the original
objects of affected charts and the original song markers alongside the timing. Similarly, a
note reshape retains any shape or path the new kind would discard. Exact undo needs those
originals, not an approximation run backward.

## Limits

Selection cannot distinguish otherwise identical notes while the format keeps notes as plain
records. History has no size limit, so long editing sessions retain all steps in memory.
Preview checks currently clone the document; a borrowed overlay is the recorded upgrade if
that cost becomes material.

Playback-time entry snaps notes as they are placed; it does not retain raw performance
timestamps for later requantisation. Hold thresholds measure source-audio time, so their
wall-clock duration varies with playback speed.
