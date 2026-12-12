---
type: Design Note
title: UI and input
description: What the editor window owns and hands on, why it is laid out as it is, and the rules its notefield, panels, timing window and dialogs keep.
tags: [ui, layout, input]
status: draft
---

<a id="user-interface-draft"></a>
<a id="built-so-far"></a>

# UI and input

The [user guide](guide/index.md) says how to use the editor. This chapter covers how the window is
put together: what the view owns and what it hands on, why the layout is as it is, and the rules
each interaction keeps. What happens to an action once the view sends it is in
[Sessions and activities](session.md) and [Editing and history](editing.md). Sound and analysis
are in [Audio and playback](audio.md), and layers have [their own chapter](layers.md).

Each section distinguishes current behavior from unimplemented proposals. The sketches and
proposed interfaces are not a committed roadmap; the
[research topics](research/topics/index.md) record the open choices.

## Boundaries

`charter-ui`'s `Window` draws into any egui `Ui` and never touches a file. Each frame it borrows
the [`Session`](session.md), draws it, and turns input into `Action`s. The host does the I/O the
session asks for and hands each `Answer` to `Window::answer`, which applies it to the session and
then reacts to the `Outcome` it returns.

The window keeps only drawing state:

- **Per song:** zoom, the notefield's gesture and scroll, physical lane-key state, artwork
  textures, and the text being typed into the song panel, the timing section and a section name.
- **For the window:** spectrum tiles, fallback fonts, the shortcut sheet's filter, the host's
  tool status and install help, and the view's own activities: settings, shortcuts, about,
  latency calibration, timing import, the timing window, resetting the timing, and the drafts of
  the new-song and format questions.

The session owns held-note positions and the chord's undo grouping; the view tracks which
physical lane keys are down and which issued a toggle action.

The per-song state belongs to the session's [generation](session.md#tickets-and-generations).
When the session installs another song, the window starts that state afresh, at the zoom the
settings give, drops the new-song and format drafts and the reset question, and makes the timing
import read its text again; an open import window keeps its text and shows what it holds for the
new song. `SongView` resets even when reopening the same path; window-owned activities and caches
have their own lifecycles.

The timing window is its own crate, `charter-timing`. It returns its edits as commands that
become session timing actions, so they go through the song model like any other edit.

Every note draws in the shared vocabulary's shapes. A plugin can supply a short glyph for its
custom kinds without drawing through egui itself ([note glyphs](rulesets.md#note-glyphs)), and no
game-specific drawing lives in this crate.

`cargo run -p charter-ui --example mock` draws a static mock of the layout below, with a made-up
song in each of StepMania, Tap Tap Revenge, osu!mania, Project Sekai and Arcaea.
`cargo run --release -p charter-ui --example performance` measures editing and drawing a large
song without a window.

## Keyboard ownership

One key can be a lane, a shortcut or a typed character, so each frame decides who gets it.

- **Questions.** A model question, tool install help or the reset-timing confirmation takes the
  keyboard whole: no shortcut and no lane key reaches the song while one is open. The view merges
  them into one order, install help first, then the session's
  [questions](session.md#questions), then the reset confirmation, and the first is the modal.
- **Latency calibration** takes the keyboard the same way, and lane keys place nothing while it
  is open.
- **Modeless windows.** Settings, shortcuts, about and Import timing take nothing. Lane keys still
  work behind them, so notes can change while one is open and no text field is focused.
- **Text fields.** A focused field takes typed keys. Save, Save as, Open, New song, Settings,
  Help, toggling the timing window and cancelling a timing search still work.
- **The timing window** takes the keys it has a use for after a click inside it, and gives them
  back after a click elsewhere. Those same global commands, and undo and redo, still reach the
  song.
- Whoever has the keyboard, a lane key coming up still ends its chord, so a question opening
  mid-chord does not leave a key held.

Every typed value applies on Enter or when its field is left, and Escape restores it. A field
left unchanged makes no edit. A value that does not read, such as a tempo that is not a number,
keeps the typed text and says why; a refused layer name also keeps the focus
([Layers](layers.md#the-layers-panel)). The *Section here* field follows the same rules.

## Main window

The sketch is the mock's, with regions that do not exist yet. The current window has the
transport under the menu bar, no inspector or problems strip, and the waveform between the timing
gutter and the lanes. The [guide](guide/getting-started.md) shows the window as it ships.

```text
+--------------------------------------------------------------------------------------+
| File  Edit  Select  Transform  Timing  View  Help                  [F1  shortcuts]   |
+-------------------+--------------------------------------------------+---------------+
| SONG              | Hard   dance-single   4 lanes                    | INSPECTOR     |
| Title   Anthem    |------+---------+----+----+----+----+---------+---| 2 taps        |
| Artist  Someone   |ruler |timing   | 1  | 2  | 3  | 4  |waveform |ov | at    13:2:0  |
| Audio   song.ogg  |------+---------+----+----+----+----+---------+---| lane  mixed   |
| Preview 45.0 s  > |  12  |bpm 180  |----+----+----+----|---===---| # | kind  tap     |
|                   |      |         |    | [] |    |    |  =====  | # | shape instant |
| CHARTS            |=now==|=========|====|====|=[]=|====|=========|[#]| sample -      |
|   Easy         4L |      |stop 0.5 | [] |    |    | [] |   ==    |[#]|               |
| > Hard         4L |      |         |    |    |    | || |  ====   | # |               |
|   Challenge    4L |  13  |         |----+----+----+----|---===---| # |               |
|   Doubles      8L |Chorus|~~~~~~~~~|~~~~|~~~~|~~~~|~~~~|~~~~~~~~~| - |               |
| [new] [copy] [del]|      |bpm 190  | [] | [] |    |    |  =====  | # |               |
| LAYERS       [+][…]|      |         |    |    | xx |    |   ==    | ! |               |
| [o] [ ] ■ Kick  52|      |         |    |    |    |    |         |   |               |
|>[o] [ ] ■ Snare 31|      |         |    |    |    |    |         |   |               |
|                   |      |         |    |    | xx |    |   ==    | ! |               |
| CHART SETTINGS    |  14  |         |----+----+----+----|--====---| # |               |
| difficulty  Hard  |      |         |    |    |    | [] |   ===   |   |               |
| meter       9     |      |         |    |    |    |    |         |   |               |
|                   |      |         |    |    |    |    |         |   |               |
| SAMPLES           |      |         |    |    |    |    |         |   |               |
| kick    kick.wav  |      |         |    |    |    |    |         |   |               |
+-------------------+------+---------+----+----+----+----+---------+---+---------------+
| PROBLEMS  3 notes inside the warp at 32:0:0 are unreachable                          |
+--------------------------------------------------------------------------------------+
| [>]  12:2:0  00:16.667 | rate 100% | snap 16th | zoom -o- | C-mod | metronome | EDIT |
+--------------------------------------------------------------------------------------+
```

**Layout.** The notefield gets the centre and most of the width. The song panel folds away;
nothing docks or floats, since one notefield has nothing to rearrange against. Docking can come
with a second view.

**Dark.** The window is dark whatever the system prefers. Charting means long sessions against a
game's dark playfield, often in a dim room, and notes read best as bright shapes on dark lanes.

<a id="sound"></a>

**Transport and status bar.** The transport toolbar holds the position as `measure:beat:tick` and
time, the [playback rate](audio.md#source-time-and-playback-time), snap, zoom and
[sound controls](audio.md#metronome-and-note-ticks). There is no tool palette; entry is
[modeless](#entering-and-selecting-notes). The status bar shows the audio's state, the selection
count and the active layer, and keeps its editing state visible when a long audio or layer name
is shortened, with the full text on hover. ArrowVortex allows rates from 10 to 400%, as charter
does, and its menu snaps, 4th to 192nd, are all exact at 960 ticks per beat.

**No inspector.** The notefield keeps the width instead. The status bar counts the selection, the
song panel sets the tempo, offset and sections at the cursor, and what keys cannot express on a
note, such as a keysound, has no place yet.

**Problems strip (proposed).** It would list warnings about a valid document, such as
unreachable notes inside a warp, and jump to them on a click. It would not list
errors, because the editor never holds an invalid document. A file that breaks a rule does not
open, and its message names where, such as `charts[1].objects[4]`. An edit that would break a
rule is refused, and the object in its way flashes, as Tempora does with a blocking neighbour.

**Menus and shortcuts.** Menus carry the common actions, and `F1` opens a searchable shortcut
sheet. Rebindable keys and a command palette are unimplemented proposals: all four major editors
surveyed ship customizable shortcuts, and Tempora's drag modifiers stay invisible until learned
([shortcuts](research/topics/shortcuts.md)).

**Narrow windows.** As the window narrows:

- the timing column gives up width before the lanes, and the audio strip disappears before the
  lanes become too narrow; at the tightest widths the ruler and timing column yield too, so every
  lane stays in reach;
- the transport drops its secondary tempo, snap, speed and zoom controls, keeping playback,
  position, sound and settings, while the menus, keys and settings still offer the rest;
- the settings window puts its page choice above its controls, the shortcut sheet stacks each key
  above its explanation, and the welcome screen stacks its Start and Recent columns, still
  centred, rather than running them off the edge;
- the new-song, song import and timing import forms scroll, so their actions stay in reach.

## Song panel

The song panel follows the document: metadata, charts, the selected chart's settings and the
sample bank.

- **Song.** The facts edit in place. A plugin's text settings, such as Tap Tap Revenge's `theme`,
  follow as fields of their own, the song's here and the open chart's under the chart list. The
  ruleset shows as it is. Until audio is chosen the panel shows "None yet" rather than a file
  name.
- **Audio tags.** An audio file's tags fill a title and artist still at their defaults, in the
  new-song form or on a new song. Where the user has written their own, charter asks before
  replacing them.
- **Charts.** The list copies ArrowVortex's, which the [format](format.md#one-ruleset-per-file)
  names as the reference. Switching charts keeps the cursor on its tick, so two difficulties can
  be compared at one spot.
- **Chart settings.** Plugins supply editable text settings, such as a TTR theme. Other chart
  settings, such as StepMania's meter and osu!mania's HP and OD, show read-only in a folded Chart
  settings section, which a chart without them leaves out. Forms for arbitrary plugin `ext`
  fields and timing values are not implemented.
- **Timing.** Laid out as osu!'s timing panel is. Point rows keep their values on one line, and
  hovering shows a long game event in full. The tempo shown is the shortest decimal, six places
  at most, that keeps the next anchor on its tick, and that is also the value typed. Its steppers,
  and F7 and F8 at the cursor, change it by 1 BPM.
- **Markers.** Rows stay compact, leaving room for every lane of an eight-lane chart at 800 points
  wide; hovering shows a long name in full.
- **Layers.** See [The layers panel](layers.md#the-layers-panel).

Every section folds from its title as well as its triangle, and is a disclosure to screen readers,
which say whether it is open.

## The notefield

```text
  ruler    timing     lanes               waveform   overview
+--------+----------+----+----+----+----+-----------+---+
|        | song     | 1  | 2  | 3  | 4  |           |   | <- whose timing; lane keys
+--------+----------+----+----+----+----+-----------+---+
|   12   | bpm 180  |----+----+----+----|-----=-----| # | <- measure line
|        |          |    | [] |    |    |    ===    | # |
|        |          | [] |    |    |    |   =====   |[#]| <- overview: visible range
|==now===|==========|====|====|=[]=|====|===========|[#]| <- now line: cursor, playhead
|   13   |          |----+----+----+----|---=====---| # |
|        | stop 0.5 | [] |    |    | [] |  =======  | # |
|        |          |    |    |    | || |   =====   | # | <- stop: time passes, no ticks
|        |          |    |    |    | || |    ===    | - | <- overview: a section
| Chorus |~~~~~~~~~~|~~~~|~~~~|~~~~|~~~~|~~~~~~~~~~~| # | <- section marker
|   14   | bpm 190  |----+----+----+----|-----=-----| ! | <- overview: a warning
|        | sm.scroll| [] | [] |    |    |   =====   | # |
|        |   0.5    |    |    | xx |    |    ===    | # | <- plugin event, raw value
+--------+----------+----+----+----+----+-----------+---+
 '----- editor ----' '---- ruleset ----' '-- editor ---'

  []  tap    ||  hold    xx  mine    =  waveform    #  density
```

### Direction and scale

Direction is a view setting: vertical with notes travelling up (the default) or down, or
horizontal with them travelling left or right. The notefield lays itself out one way, lanes
across and later notes lower, and is turned onto the screen as a whole, pointer included, so
editing and selection work the same in every direction. A default per ruleset is an unimplemented
proposal; StepMania's editor runs time downward and osu!mania's upward.

The view is time-based (C-mod): height is seconds. Zoom is in points per second, 240 by default,
where a 16th-note stream at 150 BPM sits about 25 points apart. It runs from 30 to 3000, each
step a factor of 1.25, and a song opens at the default scaled by the zoom setting's percentage.
Whether to add beat-based X-mod remains [open](research/topics/scroll-and-zoom.md#open-questions).
The modes would differ as follows:

| | C-mod (built) | X-mod (proposed) |
|---|---|---|
| Height is | seconds | beats |
| Waveform | evenly spaced | stretched per tempo |
| A stream | spacing follows tempo | same spacing at any tempo |
| A stop | time passes with no ticks | its audio gets no height |
| A warp | collapses to one line | keeps its height, shaded unreachable |

The notefield opens in C-mod because sync is the first task on every song
([beat detection](research/topics/beat-detection.md)), and in C-mod a timing edit moves the grid
and the notes over a waveform that stays put.

### The now line

The now line is the cursor. It sits a fifth of the way in from the edge the notes come from,
leaving most of the view for what comes next, and during playback the chart scrolls past it as in
the game. With the audio latency calibrated, it shows what is heard rather than what plays
([Latency calibration](#latency-calibration)).

The mouse wheel moves the cursor a snap a notch, and Shift with the wheel a measure a notch; some
wheels turn sideways under Shift, and either way counts. Touchpads and smooth wheels send
fractions, which add up across frames into whole steps.

### Columns

- **Ruler.** Measures are numbered from the time-signature grid: measure 0 holds tick 0, and
  measures before it count down from -1. Markers are labelled here. Sections and bookmarks draw
  as lines across every column, since the core knows them without the ruleset.
- **Timing gutter.** It lists the anchors and events of the timing this chart uses: the four
  interpreted kinds, and plugin events by key and raw value. Its header reads `song` or `chart`,
  so before a timing edit the author knows whether it reaches every chart sharing the song's
  timing or this chart alone. A chart's own timing [replaces](format.md#per-chart-timing) the
  song's entirely, offset included.
- **Lanes.** The ruleset's lanes, drawn with the shared glyphs.
- **Waveform or frequencies.** One strip, whichever the settings choose.
- **Minimap.** Notes by lane, sections, and a box around the visible range. A click or drag
  moves the cursor there. Hidden layers' notes are left out and ghosted ones drawn faintly.
  ArrowVortex's minimap is the reference; the density, bookmark, warning and selection overlays
  in the sketch are proposals.

The lane header shows the fixed digit bindings for the first ten lanes. Wider layouts are edited
with the mouse; per-ruleset bindings and the scheme above ten lanes remain
[open](research/topics/wide-layouts.md). Headers do not arm recording lanes; a dedicated
[recording workflow](research/topics/live-recording.md#open-questions) remains an open question.

### Timing points

The timing events at one tick form one timing point, as osu! has them: one line in the notefield,
its event values stacked beneath it (`stop 0.5 s`, then `3/4`), and one handle. A tempo anchor's
BPM sits above its line. Close marker and timing lines stay visible when their labels would
overlap, and zooming in brings the labels back.

Every tempo point stays at its moment of the audio. A BPM set on one changes how many beats fit
before the next point, and the next point moves along the grid with everything after it, as EOF's
anchors and osu!'s red lines do ([Tempo edits](editing.md#tempo-edits)). A drag shows a guide
where the point will land, labelled with the time or the beat. Offset nudges are 1 ms, or 10 ms
with Shift.

An unimplemented beat-line sync proposal would use Ctrl-drag to move the origin and Shift-drag to
change the preceding BPM, borrowing Tempora's modifiers and ArrowVortex's visual-sync effect.
Today tempo points drag in the timing gutter and anchors move in the [timing window](#the-timing-window).

<a id="audio-strip"></a>

### Grid, waveform and frequencies

- The grid follows the active snap, with quarter-note lines brighter and measure boundaries marked
  separately. Like edits, its lines stay anchored at tick zero through meter changes. Measure and
  beat lines cross the lanes and the audio strip alike, which is what lining a note up with an
  onset needs.
- The waveform has its own strip. ArrowVortex draws it behind the notes; a strip keeps one width
  whether the chart has 3 lanes or 20. It draws from the peaks' min and max levels, at a level of
  detail suited to the zoom, so every view draws from the same data and can draw before decoding
  ends when the peaks were cached ([Audio and playback](audio.md#identity-and-caches)).
- Frequencies replaces the waveform in that strip, low bands on the left, and shows only while
  Waveform is on too: turning Waveform off hides the whole strip. It draws from images of
  the [spectrum](audio.md#analysis-used-by-the-view), a band a column and a 5 ms frame a row,
  which the GPU stretches over the strip and smooths between. The images are tiles of 1024 rows,
  each made the first time it shows. Each coarser level holds in a row the loudest of twice as
  many frames as the level before, down to the loudest of 2^8 frames (1.28 s) a row, so a short
  sound still shows when zoomed out, where the GPU's own shrinking would skip it. A separate
  spectrum strip remains an option.

### Without the plugin

Without the ruleset plugin, the editor draws `lanes` plain columns with one glyph per shared kind,
which is why the format keeps `lanes` on the chart. The song opens
[read-only](rulesets.md#read-only-songs), with a banner naming the missing plugin, because only
the ruleset can check an edit against the game: moving a Tap Tap Revenge shake out of the lane of
its direction is a plain lane move that breaks a rule. Selection and Copy still work. An empty
audio slot offers neither a file drop nor an enabled chooser. The layer list stays visible for
choosing a layer or selecting its notes, but layer edits, views and locks included, are disabled.

<a id="planned-plugin-drawing"></a>

### Proposed plugin drawing

Plugin drawing would keep the columns on one time axis, with the ruleset drawing and hit-testing
its own kinds in the lanes column. A plane-based ruleset could draw its own projection and add a
second view beside it. Arcaea needs one: seen from above, two arcs can meet where they are really
at different heights, so a strip beside the floor and sky would show each arc's height from the
side. The editor draws the other columns the same way in every game, which keeps game-specific
code out of the UI crate.

<a id="editing"></a>

## Entering and selecting notes

Entry is modeless, as in ArrowVortex. The [guide](guide/charting.md) lists every key; these are
the rules behind them.

- **Lane keys** place notes on the now line, on the [active layer](layers.md#editing). After a
  placement the cursor moves on one snap (auto-jump), so each note of a stream takes one
  keystroke ([note entry](research/topics/note-entry.md)). It moves once every lane key is up,
  so keys held together place a chord on one tick. A lane key on a note removes it and leaves the
  cursor where it is. Holding a lane key while the cursor moves stretches its tap into a hold to
  the cursor. Shift with a lane key places a mine.
- **The mouse selects.** A click or a marquee replaces the selection; Shift adds to it and Alt
  takes from it.
- **Ctrl turns the mouse to placing.** A click toggles a tap on the nearest snap line, Ctrl+Shift
  a mine, and a drag along a lane draws a hold, showing its body to the snap line under the
  pointer before release.
- **A plain drag from a note** moves it, or the selection it is in, by whole snaps and across
  lanes, kept on the lanes, with an outline where the notes will land. Letting go moves them as
  one step, and a move onto a note that stays is refused.
- **The right-click menu** leaves the cursor where it is. What it pastes or places goes on the
  line clicked, through the `Here` and `PasteHere` actions ([Clipboard](session.md#clipboard)).
- **While playing**, a lane key places a snapped note at once on the active layer, earlier by the
  input latency, and a chord and its holds undo together. Whether to add a dedicated recording
  workflow, and which capture and undo rules it would use, remain
  [open questions](research/topics/live-recording.md#open-questions).

Undo takes back one edit and returns to the chart and cursor it was made at, as Moonscraper's
returns its camera ([undo model](research/topics/undo-model.md)). One lane key press is one step,
and so is a hold drawn from the note it grew out of, a move or deletion of a selection, a chord
recorded while playing, or a song panel field. [History](editing.md#history) says how steps are
recorded and merged.

## The timing window

Timing > Timing window, Ctrl+T, opens the timing window. It follows the Beatline specification for
the parts in scope; the [guide](guide/timing.md) walks through it and
[sync workstation](research/topics/sync-workstation.md) records the reasoning.

### Layout

- It opens on **rows of audio time**, each one, two, four or eight seconds and labelled by its
  start. The waveform never moves, and an edit moves the grid lines and anchors over it, since
  every timing point is a moment of the audio.
- V, or the toolbar's Layout, switches to **rows of bars**: half a bar, one, two or four bars
  each, with a tenth of the bar before shown ahead of each downbeat. These keep the grid still and
  slide the audio under it, as Tempora and the Beatline specification do. Both layouts draw the
  audio at the times the song's anchors give it.
- Downbeats draw thick and beats solid, with the beats numbered. Lines between them are dashed, or
  dotted on triplets. The grid runs from 1/1 to 1/32 of a whole note on keys 1 to 0, a quarter by
  default, and restarts on every downbeat.
- The waveform shows here whether or not the notefield's is on.

### Anchors

Every BPM change is an anchor pinning a beat to a moment of the audio, as in
[sync anchors](research/topics/sync-anchors.md). Edits rebuild the tempo from the anchors, so the
others keep their moments ([Tempo edits](editing.md#tempo-edits)).

- **Adding.** A click, or A at the playhead, adds an anchor. Its moment snaps to the strongest
  onset within 25 ms and its beat to the grid. It is refused within half a grid step of another,
  and is auditioned from a beat before, the lead held between 150 and 600 ms.
- **Dragging.** A drag on an anchor moves its beat, Ctrl-drag its moment, and Shift makes either
  ten times finer and unsnapped. A drag elsewhere selects the anchors inside. An anchor never
  passes its neighbours: the drag stops short and the neighbour pulses for 0.8 s. A refused edit
  pulses red, distinct from the warning amber an anchor may already be drawn in.
- **Keys.** J and K focus the previous and next anchor, and Ctrl+A selects them all. Left and
  Right nudge the moment by 1 ms (Shift 0.1 ms, Ctrl 10 ms), as does Ctrl+wheel (Shift 0.1 ms);
  Up and Down move it a grid step. + and − set the tail tempo by 0.1 BPM (Shift 1 BPM). Delete
  removes. The toolbar's Start BPM sets the first anchor's tempo from anywhere.
- **Nudge runs.** Nudges of the same anchors, each less than 0.8 s after the last, join one undo
  step. A refusal, a different selection, closing the window, or any other change to the song,
  undo included, ends the run.

### Measuring

The window measures the map against the onsets the host finds in the audio
([onset detection](audio.md#analysis-used-by-the-view)).

- Ticks along each row's foot mark the onsets. A strip under the row is coloured by how early or
  late each onset near a line falls, at full strength by 20 ms. An onset more than 30% of a grid
  step from its nearest line is taken as off the grid on purpose, such as a syncopation, and not
  measured.
- A badge marks a bar whose median error is over 5 ms.
- The issue list holds bars that far off, segments shorter than a beat, tempo jumps between
  neighbours over 3%, anchors more than 2 ms from their onset, and meter changes without an
  anchor. N and Shift+N step through it. Issues and refusals name the moment they are at, and a
  refused edit says why in the status line.
- The inspector shows the focused anchor's moment, bar position, tempo and distance to its onset,
  on it when under 1 ms, each editable, with its segment's fit error and coverage beside them.

### Fit previews

F fits the focused anchor, or the selection, to the onsets by least squares, and Shift+F to half
BPMs. The result is a preview until Enter applies it as one edit; Escape dismisses it. A preview
keeps what it was computed from: the timing, the grid, the onset sensitivity, the onsets, and the
anchors fitted. If any of them changes first, the preview is discarded rather than applied to a
map it no longer describes. D and Shift+D double and halve the tempo.

### Listening

- Space plays and pauses, and Enter plays from a beat before when no preview waits. O follows the
  playhead.
- L loops the bar under the cursor and Shift+L the selection, with the metronome. The loop's ends
  follow the map, and a committed edit plays it again from its start so the fix is heard at once.
- R switches to the alternate speed, 60% unless the Sounds page says otherwise, and back.
- C turns the metronome on and off, and it stays muted while Shift+C is held. The window owns that
  hold: closing the window, or losing the song, while Shift+C is down unmutes it, so a mute never
  outlives its key. The metronome can follow the window's grid, with the clicks between beats at
  their own volume.

<a id="keyboard"></a>
<a id="not-built-yet"></a>

### Keys and limits

`?` lists the window's keys in a scrolling sheet, stacked when narrow so the rows and inspector
stay in view. Escape cancels what is in progress, then clears the selection.

Not built yet, from the specification: scrub, pan split, count-in, the magnifier, locks, the meter
dialog, the command palette, the overview, beat-stack view, auto-seed, suggested anchors, tap
tempo and band solo. Selection changes are not undo steps.

## Latency calibration

Settings > Sounds calibrates latency, as does Playback > Calibrate latency. Both latencies are
milliseconds from −500 to +500, 0 by default; the
[calibration research](research/topics/input-latency-calibration.md) explains why there are two.

A click plays 32 times after a 1 s lead-in, at the song's first tempo folded into 60 to 180 BPM,
in the metronome's sound with its measures accented.

- **Audio latency** is set by ear, moved until an 80 ms flash lands on each click heard. The
  cursor then shows what is heard rather than what plays, and the status line says so.
- **Input latency** is measured: the median of how late sixteen taps along come, past the audio
  latency. A lane key pressed while playing places its note that much earlier than the cursor,
  and a hold's end likewise.
- Settings kept by older versions held one `latency_ms`; it is read as the input latency.

The clicks are mixed into the music before it plays, so they need no correction of their own.

## Timing menu

- **Reset timing…** asks first, then puts 120 BPM in 4/4 from 0 ms in place of the open chart's
  timing as one step. Every BPM change, meter, stop and game timing event goes, and the notes keep
  their beats.
- **Find timing with Beat This!…** and **Find timing with Mapperatorinator…** draft the open
  chart's timing from its audio, then ask "Use the timing found?" with a summary of it. *Use it*
  replaces the timing as one undo step; *Keep the current timing* discards the result. There is no
  picker among candidates
  ([suggestion UI](research/topics/suggestion-ui.md)). [Automatic timing](autotiming.md)
  describes both. The first run of each asks before downloading its model, and the status bar
  shows progress. A disabled finder says whether audio is missing, a search is under way, or the
  song is read-only. Without a usable graphics card, Mapperatorinator asks whether to run on the
  CPU.
- **Import timing…** reads another program's timing, pasted or from a file, and shows what it
  holds before it replaces the timing the open chart edits, whole, as one step; stops, warps and
  other timing events the import lacks go too, although the window's note names only the tempo,
  meters and offset. Each plugin may
  read a format ([Timing import](rulesets.md#timing-import)). osu!mania reads osu!'s
  `[TimingPoints]`, placing each red line from its own moment so rounding never adds up past half
  a tick; the [osu!mania section](rulesets.md#osumania) has the rules, and the window lists what
  the import left out.

<a id="files"></a>
<a id="modes-and-dialogs"></a>

## Dialogs and the welcome screen

- **Welcome screen.** With no song open, the centre offers the ways to start, each with its
  shortcut, beside the last ten songs, each named over its folder. A folder too long for its row
  loses folders from its start, so those nearest the song stay. Import song… shows only when a
  plugin reads another game's songs, naming the games. Audio dropped on the screen starts a new
  song.
- **Windows and questions.** New song, format choice, timing import, settings and model-download
  consent each have a window or a question.
- **Unsaved changes.** Closing the window, or opening another song, the demo or an import, over
  unsaved changes first asks whether to save them. Starting a new song does too, and Cancel keeps
  its filled-in draft. The flow is [the session's](session.md#unsaved-changes-closing-and-replacing).
- **Import and export** go through the plugin's song formats ([Ruleset plugins](rulesets.md)).
  When several formats share the file's extension, a question asks which game the file is for.
  Both report known losses after converting, without a step to confirm them
  ([loss reports](rulesets.md#loss-reports), [export loss reporting](research/topics/export-loss-reporting.md)).
- **Recovery.** The recovery file lives in charter's data folder, never beside the song, and
  snapshots are separate from it; [Autosave and snapshots](session.md#autosave-and-snapshots)
  gives the rules and [Files and recovery](guide/files.md) the user's view. Turning autosave off
  stops new autosaves and leaves one already kept for the next start.
- **Open recent.** File > Open recent lists the last ten songs opened or saved, latest first, and
  clears them. A failed open removes an entry only when its file was not found. Restore defaults
  asks first and keeps the list, the latency calibration and whether ffmpeg's install help was
  already offered.
  Settings… sits at the bottom of Edit, and the demo song in Help.
- **Settings** has a sidebar of pages, each setting with a line on what it does and on/off
  choices as switches. Only settings changed from their defaults are kept, so one left alone
  follows its default when a later version changes it, and one a later version cannot read falls
  back to its default alone.
- **File drops under Wayland.** Nothing can be dropped on the window there, since winit takes no
  drops yet ([winit#1881](https://github.com/rust-windowing/winit/issues/1881)), so the window
  offers only its choose buttons and says why on hover.

<a id="look"></a>

## Look and accessibility

- The look follows pro audio and creative tools: a transport toolbar under the menus with a large
  position readout and grouped tempo, snap, speed and zoom controls, collapsible sections in the
  side panels, the notefield in a dark well, and one blue accent for selection and primary
  actions.
- Inter is bundled under `crates/charter-style/assets/fonts` with its OFL licence;
  `egui-phosphor` supplies the icon font ([Packaging](packaging.md)). The system's Japanese,
  Chinese and Korean fonts follow the text fonts whatever the locale, found with the
  `system-fonts` crate and read once, so titles in those scripts draw.
- Colours are kept apart by what shares a surface, not by taste:
  - a layer's colour stays at least 15° of hue from the section and bookmark markers and from the
    accent, and its stripe down a note's leading edge sits on a lane-dark gutter, so it reads
    whatever kind of note it marks;
  - the eight layer colours also differ in lightness. Tests check pairwise OKLab distance under
    typical vision and three specified colour-vision-deficiency simulations; these checks do not
    establish distinguishability for every viewer;
  - the timing window gives blue to the waveform, orange to anchors, and a green-and-magenta pair
    to the early and late estimates, which lie on top of both. Early ones fill the top half of the
    strip under a row and late ones the bottom, so the pair reads without colour;
  - a selected anchor draws at twice the playhead's width, since both are near-white.

  `charter-style`'s tests hold each of these.
- Messages float over the canvas rather than moving it, and each is an assertive live alert, so a
  screen reader reads a failure out as it appears. An error names each cause behind it, `: `
  apart, leaving out a cause the message before it already repeats.
- A toolbar button that holds a state, such as the metronome, reports that state under one name as
  well as lighting up, since the accent alone says nothing to a screen reader.
- An off switch or checkbox is a dark well whose edge reaches 3:1 against the panels behind it,
  that edge being all there is to find the control by, and it stays unlit beside the accent fill
  of one that is on. An unlocked layer's lock icon reaches the 3:1 non-text minimum without
  hover, and its button reports locked or unlocked under one steady name.

## Crashes

A panic prints color-eyre's report on the terminal, with a backtrace when `RUST_BACKTRACE=1` is
set, and writes `crash-<seconds since 1970>.txt`, with the panic and a backtrace whatever the
variable says, to the data folder. A panic on the window's own thread also shows a dialog saying
charter will close, naming the report when one was written and asking for it on an issue, and
saying the last autosave will be offered on the next start. A panic on a worker thread, such as
the timing finder's, writes the file alone.
[Files and recovery](guide/files.md#crashes) tells users what to do with it.

<a id="open-for-the-next-pass"></a>

## Open questions

- The waveform behind the notes instead of beside them
- Defaults per ruleset if more view modes are added
- Whether a dedicated recording workflow is needed, and its capture and undo rules
- Test play, which osu! and Quaver have and charter leaves out
- Dropping selected notes onto a layer row; the [Layers](layers.md#editing) menu and keys move
  them today
- Two charts side by side, which the column layout would allow
- Plugin timing keys too long for the gutter, such as `osu_mania.scroll_speed`
