---
type: Design Note
title: UI and input
description: Why the view shares a time axis, keeps entry modeless, and arbitrates focus without owning song changes.
tags: [ui, layout, input]
status: draft
---

<a id="user-interface-draft"></a>
<a id="built-so-far"></a>

# UI and input

The [guide](guide/index.md) explains how to use the editor. This chapter explains the choices
behind its view and input boundaries. [Sessions and activities](session.md) owns the song and
questions, [Editing and history](editing.md) owns changes to it, and
[Audio and playback](audio.md) owns sound and analysis.

## Boundaries

The window draws a borrowed session and sends edits back to it. It keeps presentation state,
not another copy of the song: a gesture or draft belongs to the song it was started for, and
replacing that song must not let stale input edit the next one. Timing-window edits cross the
same model boundary as notefield edits. Files, playback devices and other effects belong to the
host, not the view. This separation lets the model refuse an invalid or game-incompatible edit
without asking the drawing code to repair it
([the validation boundary](architecture.md#the-validation-boundary)).

The shared note shapes and optional short plugin glyphs let the view identify a game-specific
note without putting that game's drawing rules in the UI. A different game-specific projection
would need an explicit plugin surface, not a special case in the notefield.

The main viewport animates even when the song does not change. That made egui's immediate-mode
model a reasonable fit, with drawing APIs and widgets that avoid a custom input/widget system.
This was a qualitative choice, not a benchmark showing egui faster than other frameworks.

## Main window

The notefield gets the centre and the width; the song panel can fold away. A dockable layout
would have little to rearrange while there is only one chart view. The window stays dark to keep
bright note shapes legible during long charting sessions. These are choices about the working
surface, not a commitment to the exact arrangement of controls shown in the
[current window](guide/getting-started.md).

<a id="song-panel"></a>

The side panel keeps song facts and the selected chart's context together. In particular, a
timing label must tell an author whether an edit changes shared song timing or this chart's
timing alone ([per-chart timing](format.md#per-chart-timing)). Collapsing sections and keeping
their state accessible to screen readers matter more than keeping every field visible at once.

<a id="sound"></a>

The transport keeps the playback position and editing context visible rather than requiring a
tool mode. Narrow windows should surrender secondary controls and audio-strip width before
making lanes unreachable; the same actions must remain available through menus or settings.
The [guide](guide/index.md) documents the controls that actually ship.

<a id="the-notefield"></a>

## Shared time axis

<a id="direction-and-scale"></a>

The notefield is time-based: equal distances mean equal seconds. A timing correction moves the
beat grid over audio that stays put. A beat-based view would keep streams evenly spaced through
tempo changes, but would stretch the waveform, give a stop no height, and represent a warp
differently. Direction is a view choice rather than a change to the chart; the interaction must
still describe the same musical positions when the view turns.

Anchoring zoom at the cursor's now line keeps the edited moment stationary while the time
scale changes.

<a id="the-now-line"></a>

The now line connects the cursor to what the editor plays. During playback it represents what
is heard after audio latency is accounted for, while input latency corrects notes captured
from keys. Treating those as one offset would confuse listening with recording
([latency calibration](#latency-calibration)).

<a id="columns"></a>

<a id="timing-points"></a>

Ruler, timing, lanes and audio share the time axis. Beat lines cross lanes and the audio strip
so an onset can be compared with the note placed against it; the timing context remains visible
beside that comparison. A tempo anchor represents a moment of audio, not a fixed visual row:
changing the preceding tempo changes its beat position while its moment remains pinned
([tempo edits](editing.md#tempo-edits)). Game timing events can be shown as data without
claiming the core understands their meaning.

<a id="audio-strip"></a>

<a id="grid-waveform-and-frequencies"></a>

A separate audio strip holds its width independently of the game's lane count.
The choice of waveform or frequencies is a way of seeing the *same* audio
axis, not a second timing source. [Audio and playback](audio.md#analysis-used-by-the-view)
covers the analysis.

<a id="without-the-plugin"></a>

A missing or refusing ruleset plugin leaves a song readable and viewable but not editable:
only that plugin can judge whether an apparently ordinary lane edit violates the game's
meaning. Plain lanes and shared glyphs still provide a useful view
([read-only songs](rulesets.md#read-only-songs)). This is a refusal boundary, not a cue to guess
at game rules in the UI.

<a id="editing"></a>

## Entering and selecting notes

Entry is modeless, following ArrowVortex: moving through the song, placing notes and selecting
them should not require repeatedly switching tools. Selection and edits remain distinct. A chord
belongs to one position and one undoable gesture; a hold extended from a note should not leave
an unrelated half-edit in history. Plugin checks still decide whether the result is legal.
The [charting guide](guide/charting.md) has the actual controls; the
[history chapter](editing.md#history) explains how changes are grouped.

## Keyboard ownership

The same physical key can be a lane, a shortcut or text. A focused text field or timing window
must be able to take the keys it uses, while a question or calibration takes
the keyboard as a whole; otherwise answering a question could place a note behind it.
Modeless windows do not, by themselves, turn off chart entry. Releasing a held lane key must
still end its gesture when focus changes, or a modal question could leave a chord held after
the question closes. The session owns questions and edits; the view coordinates who receives
input ([questions](session.md#questions)).

## The timing window

<a id="layout"></a>

Rows of audio time keep the waveform still while anchors and beats move over it. Rows of bars
instead keep the grid still and slide the audio under it. Both expose the same mapping between
beats and recorded sound; neither changes the song by merely changing layout. The
[timing guide](guide/timing.md) explains use.

<a id="anchors"></a>

An anchor pins a beat to a moment of audio. Other anchors keep their moments when a segment's
tempo changes, so a correction in one stretch does not move a later stretch off the music.
Crossing neighbouring anchors or accepting a refused edit would defeat that promise; feedback
needs to distinguish a refusal from an imperfect fit.

<a id="measuring"></a>

Onsets and fit errors are aids to hearing, not a verdict that every sound belongs on the grid.
Syncopation can be intentional. The window can identify suspect stretches and let an author
listen rather than silently correcting them.

<a id="fit-previews"></a>

A proposed fit stays a preview until accepted. If its anchors, onset analysis, grid or timing
change meanwhile, applying it would act on a song it no longer describes; the preview must be
discarded.

<a id="listening"></a>

Looping after an edit helps compare the correction with what is heard. Temporary metronome
muting belongs to the timing window's keyboard activity: closing the window or replacing the
song must not strand it muted.

<a id="keyboard"></a>

<a id="keys-and-limits"></a>

The timing window needs keyboard focus for its own work without making global file actions
unavailable. The [timing guide](guide/timing.md) documents its current controls.

<a id="timing-menu"></a>

Timing replacement deserves a separate decision from adjusting an anchor. Resetting timing
asks first; an automatic search offers its result for acceptance
([automatic timing](autotiming.md)); an import can replace *all* the current chart or song
timing, including events the source lacks, while notes retain their ticks. The timing-import
window currently shows the parsed timing and known omissions before *Replace the timing*;
this is not how song import or export loss reports work, which appear after conversion
([timing import](rulesets.md#timing-import),
[loss reports](rulesets.md#loss-reports)). These are song changes, with the same undo and
read-only rules as other edits.

## Latency calibration

Audio latency aligns the visible cursor with heard sound. Input latency compensates for when a
live key press is captured. Keeping them separate prevents an adjustment made for listening
from moving recorded notes in the wrong direction.

<a id="files"></a>

<a id="modes-and-dialogs"></a>

## Dialogs and the songs page

Starting another song, opening a file or importing over edits must first resolve unsaved
changes; the window presents the question while the session owns the decision
([unsaved changes](session.md#unsaved-changes-closing-and-replacing)). Song import and export
report known losses after conversion, without pre-write consent to those losses. A game export
is not a native backup
([loss reports](rulesets.md#loss-reports)). Recovery and snapshots belong to the host and
session, not a second UI copy of the song
([autosave and snapshots](session.md#autosave-and-snapshots),
[files and recovery](guide/files.md)).

Native window support also limits the interface: Charter's current winit integration does not
deliver file drops under Wayland
([upstream history](https://github.com/rust-windowing/winit/issues/1881)), so choosing a file
must remain possible without dragging it onto the window.

<a id="crashes"></a>

A crash can leave unsaved work; reporting it and offering recovery are host concerns. The
window can tell the user where to find a report and that it will close, but must not imply the
in-memory song has been saved ([crash recovery](guide/files.md#crashes)).

<a id="look"></a>

## Look and accessibility

The look is graphite surfaces stepped by depth rather than outlined, with two accents that never
stand in for each other: coral for what is primary (play, the cursor and the chart being edited)
and aqua for what is chosen (the selection, keyboard focus and the active layer). Each transport
function wears a colour of its own on its label, like the keys of a hardware sampler. Figtree
sets words and JetBrains Mono every number, so readings that change keep their width.
`DESIGN.md` at the repository root records the tokens and components in full.

Note kinds and game colours carry meaning; a layer colour must not replace them
([layer drawing](layers.md#drawing)). The accents keep clear of them in hue: aqua sits between
the teal and blue layers, and coral, near the red layer's hue, marks the cursor's line and the
chart, never a note. Contrast cannot depend only on a filled accent: an off
control, an unlocked layer and a selected anchor need visible shapes without hover or colour
alone. Controls that hold a state must expose that state by name to assistive technology, and
failure messages must be announced without moving the canvas. Typeface fallbacks allow song
titles in scripts absent from the bundled fonts to draw; the
[packaging chapter](packaging.md) covers bundled assets.
