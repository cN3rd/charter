---
type: Design Note
title: Layers
description: Why layers organise parts of one chart, which state is saved, and why visibility does not change chart validity.
tags: [ui, layers, format]
status: stable
---

# Layers

A chart often follows several parts of the music: a kick, a vocal line, a fill. Layers let an
author work against one part while keeping the others as context, then bring them together into
the single chart the game plays. Quaver's named, coloured and hideable layers were a reference
([Quaver's editor interface](https://quavergame.com/docs/skins/editorinterface)); Charter also
needs to keep the separate difficulties of one song distinct.

The [format](format.md#layers) specifies the saved fields. The
[charting guide](guide/charting.md) explains the controls, and
[Editing and history](editing.md#layer-identity) explains stable layer identity.

## What a layer is

Layers belong to a chart rather than the whole song. An Easy chart can thin a part that an
Expert chart uses in full, without requiring the same layers to mean the same notes in both.
Every note belongs to one layer, but the *chart* is all its layers together. Visibility and
locks help an author work on a part; they do not exempt hidden notes from format validation,
plugin checks, saving or export. Otherwise a chart could appear valid until someone revealed
a conflicting layer. A conflicting placement is refused even when the other note is hidden
([format validation](format.md#well-formedness)).

Charts without explicit layer data still open as a chart with one layer. This keeps older files
usable; the [format specification](format.md#layers) owns the exact representation and
validation rules.

## The layers panel

Keeping layers beside their chart makes it clear which difficulty is being organised. An
active layer directs new notes, while shown, ghosted and hidden views let an author choose how
much of the other work to see. Ghosted notes provide reference without accidentally joining a
selection; hidden notes do not draw. A lock blocks selection and editing without hiding the
notes. Only shown, unlocked layers accept edits.

The active layer is working context, not a saved property of the song or an ordering rule
shared across difficulties. A read-only song may
still show the layer organisation, but cannot change its saved views or locks
([read-only songs](rulesets.md#read-only-songs)).

<a id="solo"></a>

Soloing temporarily changes the saved views to isolate one layer and remembers the prior views
for restoration. The remembered views are transient, separate from the saved visibility.
A solo itself changes the file's visible state and therefore belongs in undo; the memory of
what to restore does not.

## Drawing

Layer colour gives an author a way to distinguish parts, but it cannot overwrite game meaning:
StepMania, for instance, uses note colour to communicate beat position. A narrow edge mark
preserves the game's note shape and colour; whole-note tinting is an optional view, not the
default. Visibility carries meaning without relying on colour alone. The minimap follows the
same visibility choice as the notefield.

## Editing

Placing and pasting target the active editable layer, making the destination explicit rather
than guessing it from layer names; duplicating within a chart keeps the notes' existing layers.
Selection takes notes from editable layers only, so selecting a busy
passage need not change hidden or ghosted reference material. Reorganising layers is still a
real edit: copying a part into another difficulty can encounter notes already there, and an
incompatible result must not bypass the destination chart's validation. The
[guide](guide/charting.md) has the operations and keys.

<a id="keys"></a>

There is no independent “layer edit mode”: the same selection and note-edit boundaries apply
whether notes were placed with a key, pasted or moved. Shortcuts are documented in the
[shortcut guide](guide/shortcuts.md), not fixed by this chapter.

## Playback

Only shown layers produce note ticks, letting an author listen to one part against the song.
Ghosted layers stay silent even though they remain visible as reference; the metronome is
unaffected.

## Undo

Layer arrangement, views and locks are saved organisation. Changing them is undoable and marks
the song unsaved just as changing a note does; otherwise the file could change while the
history and unsaved indicator disagreed. Saving views and locks makes that organisation
portable, at the cost of keeping personal viewing choices in the chart. The active row and the
views remembered for solo are transient working context, not extra saved fields.
[Editing and history](editing.md#layer-identity) covers how a layer retains its identity through
renames and reordering.

## In the file

The [format's layer section](format.md#layers) specifies how optional layers and note
membership are written, including how older files without them are read. Saving the native
chart retains its organisation. Export does not filter notes by layer visibility or locks,
but the target format's conversion limits still apply. A game export merges layers and cannot
be relied on to preserve their names, colours, order, visibility or locks. Tap Tap Revenge's
exporter reports those losses
([loss reports](rulesets.md#loss-reports)), but a game export is **not a backup of the native
Charter file**. Keep the native chart to preserve the organisation.
