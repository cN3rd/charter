---
type: Design Note
title: Ruleset plugins
description: The RulesetPlugin contract, how charter checks edits through it, how plugins import and export songs and report losses, and what each built-in ruleset owns.
tags: [plugins, rulesets, format, draft]
status: draft
---

# Ruleset plugins

A ruleset plugin teaches charter one game. It is a crate under `plugins/` that turns a
`ValidDocument` into the game's typed model and back, and implements `charter-plugin`'s
`RulesetPlugin` trait so the editor can ask it questions. Plugins depend only on
`charter-document` and `charter-plugin`, the same public surface a third-party plugin would use.

**Every plugin is compiled in.** `charter-app` registers the built-in plugins as
`&'static dyn RulesetPlugin` values; nothing loads a plugin at runtime. How a separately built
plugin would load is [open](research/topics/plugins.md). The trait is not a stable ABI.

## Shipped rulesets

| Game | Namespace | Charts | Notes |
|---|---|---|---|
| StepMania | `sm` | Its styles, such as dance-single and pump-double | Taps, holds, rolls, mines, lifts, fakes, auto keysounds |
| Tap Tap Revenge | `ttr` | 3, 4 or 5 lanes, in levels from Easy to Extreme | Taps, holds, shakes, slices, mega taps |
| osu!mania | `osu_mania` | 1 to 10 keys, or an even count up to 20 | Taps, holds |

What each reads and writes is under [Built-in rulesets](#built-in-rulesets).

## The contract

`RulesetPlugin: Debug` has two required methods. Everything else has a default, so a plugin opts
into each capability.

| Method | Answers | Default |
|---|---|---|
| `id` | The ruleset id its documents carry in `ruleset.id` | Required |
| `check(DocumentView)` | Whether the game can represent this document | Required |
| `name` | The game's name | The `id` |
| `layout_kind` | What the game calls a layout, such as "Style" | "Lanes" |
| `layouts` | Lane layouts a new song can have, the usual one first | None, so it cannot start songs |
| `difficulties` | Standard levels and presets of chart names | None |
| `text_settings` | Settings the editor shows as text fields | None |
| `note_changes` | Changes it offers for selected notes | None |
| `note_glyph(object, lanes)` | A short glyph to draw on a note head | None |
| `new_song(&NewSong)` | A song with no notes | Error: "… cannot start songs" |
| `demo_song` | A ready-to-edit example | None |
| `timing_format` | A timing format it reads | None |
| `import_timing(text, into)` | Timing for a song from text in that format | Error: "… imports no timing" |
| `song_formats` | Song formats it imports and exports | None |
| `import_song(format, bytes, companions)` | A song from another program's files | Error: "… imports no songs" |
| `export_song(format, song, audio)` | Another program's files from a song | Error: "… exports no songs" |

Errors cross the boundary as `Box<dyn Error + Send + Sync>`, and the editor shows their text.

<a id="read-only-songs"></a>

## Checking songs and edits

`check` reads a document as the game's song and keeps only whether that worked. The editor
calls it at two points:

- **Opening.** A song opens for editing only when a registered plugin's `id` matches its
  `ruleset.id` and `check` accepts it. Otherwise the song opens **read-only**, with
  `ReadOnly::NoPlugin` ("charter has no … plugin") or `ReadOnly::Refused` ("the … plugin cannot
  read this song: …"). A read-only song can be viewed and played, but every edit, undo and redo
  is refused with `Refusal::ReadOnly` ("the song is read only").
- **Every edit, undo and redo.** The editor applies the change to the document, runs format
  validation and then the plugin's `check` on the result, and commits only if both pass. An edit
  the game cannot represent is refused with the plugin's reason and the song stays as it was.
  [Editing](editing.md#transactions) describes the transaction.

Every plugin-supplied change, whether a text setting, a note change or imported timing, goes
through the same check. Plugins return proposed values; the editor applies them to the live song.

## Typed song models

Each built-in plugin's `Song` type is the game's model over a document. The built-in plugins
follow these rules, which a third-party plugin is free to follow too:

- Reading fails on anything the game cannot represent, such as a stop in osu!mania, a keysound
  in Tap Tap Revenge, or a key in the ruleset's own namespace that it does not define.
- Data other plugins left behind is skipped, since their keys and `other` events are theirs to
  read.
- Writing produces a validated document holding the ruleset's own data. The typed model is a
  view, so reading and writing back drops other plugins' data. The editor never writes a song
  through the typed model: it edits the document and asks `check`, so other plugins' data
  survives editing.
- Every ruleset keeps the song's markers of the shared kinds, `section` and `bookmark`, and none
  defines a kind of its own. StepMania's `#LABELS` are section markers.
- A song is checked when built, by reading or by `Song::new`, against the ruleset and every
  document rule, and cannot change after. Writing one therefore cannot fail.
- Each built-in ruleset writes its crate version as `ruleset.version` and does not yet compare
  the version when reading.

## Plugin vocabulary

Each plugin's vocabulary is an enum in Rust and text only in the document: StepMania's styles and
difficulties, Tap Tap Revenge's lane counts, levels and note kinds, and osu!mania's key counts.

`charter_plugin::vocabulary!` declares a plugin's words in its namespace once, as a closed enum
implementing `Vocabulary`. Parsing a [key](format.md#identifiers) gives `Spelled::Known(word)`,
`Spelled::Unknown` for a word in the plugin's namespace that it does not define, which the plugin
rejects, or `Spelled::Foreign` for another namespace's word, which it leaves alone. Where a plugin
defines no words at all, such as among properties, `first_owned` finds the least key of its
namespace, which its check then refuses as unknown. Parsing scans the word list linearly, as a
plugin owns a handful of words.

## Starting songs

- `name` is the game's name.
- `layouts` lists the lane layouts a new song can have, each a name and a lane count, the usual
  one first. A plugin without layouts cannot start songs.
- `layout_kind` says what the game calls a layout.
- `demo_song` optionally supplies a ready-to-edit example; StepMania owns the built-in demo, a
  song with two difficulties over varied timing.

`new_song` makes a song with no notes from a `NewSong`: metadata, a layout index and a list of
`NewChart`s, each a name and an optional level index into `difficulties`. Every chart sits on that
layout, at 120 BPM in 4/4 from an anchor at tick 0 on second 0.

- StepMania's layouts are its styles, and a chart whose name spells a difficulty, such as `Hard`,
  gets it; others are `edit`, all at meter 1.
- osu!mania's are its key counts, 4K first, with HP and OD 5.
- Tap Tap Revenge's are its 3, 4 and 5 lanes.

## Difficulties

A game whose charts come in standard levels says so with `difficulties`. It holds the levels,
easiest first, alongside presets that each pick some of them and name their charts. A new song's
chart then carries its level by index beside its name, so the name can be what the game calls it
while the level stays known.

Tap Tap Revenge's levels are Easy, Medium, Hard and Extreme, kept as a chart's `difficulty`
setting (`easy` to `extreme`). Its presets are the two shapes custom charts take, standard Extreme
alone or every level, and the renamings of two of its games: Tap Tap Reloaded calls Medium, Hard
and Extreme `Metallica`, `Downloads` and `Customs` and has no Easy, and Tap Tap Hardcore calls the
four `Extreme`, `Intense`, `Severe` and `Customs`.

## Text settings

A plugin names the settings it reads as text with `text_settings`: each a key, a name, what it
does, and whether it sits on the song or on each chart (`SettingScope`). The song panel shows a
field for each, the song's under the song's facts and a chart's under the chart list. The editor
writes the text as a JSON string under that key in `settings`, and clearing the field removes the
key. Every change goes through the plugin's check like any edit.

Tap Tap Revenge has one of each, `theme`: the song's names the theme every level plays in, such as
`DeltaHeavyTheme`, and a chart's names the theme of that level alone. A new song, and each level it
starts with, plays in `TTRDJ`, the game's own theme; a song read without a theme keeps none.

## Note changes

A plugin offers changes for the selected notes with `note_changes`, each a name, what it does and
the function that makes it: `fn(&Object, LaneCount) -> Option<Object>`, which turns one note of a
chart so many lanes wide into another, or leaves it alone by returning `None`. There is no id to
match: the plugin hands over the behaviour itself, so a change the plugin does not offer cannot be
asked for. The editor addresses a change by its place in the list (`ChangeIndex`).

The editor lists them in the notefield's right-click menu and applies one to the whole selection
as one undo step, checking the result as it checks any edit. Notes a change makes the same merge
into one, and the changed notes stay selected. Tap Tap Revenge offers four:

- Arrow, a shake: left on the first lane, right on the last, down between.
- Slice: left on the left half of the lanes, right on the right.
- Big tap: a mega tap across every lane.
- Tap: back to a tap on the note's first lane.

The editor's mirror is not a note change. It flips lane positions structurally and relies on the
check; no hook yet lets a plugin invert a direction stored in a kind or `ext` during a mirror. See
[Extensibility](format.md#transforms-that-need-the-plugin).

## Note glyphs

A plugin can supply a short `note_glyph` for a custom note without depending on the drawing
framework. Tap Tap Revenge uses directional arrows for shakes, `L` and `R` for slices, and `M`
for a mega tap. The shared notefield draws that glyph on the note head.

## Timing import

A plugin can read another program's timing. `timing_format` supplies a `TimingFormat`: the
format's name, file extensions, and example text for the chooser and paste field. `import_timing`
turns text in it into an `ImportedTiming` for a given song: a `Timing` at that song's resolution
and a `left_out` list of what it could not carry.

Any song can take timing from any plugin's format, so a plugin keeps its own timing events, such
as osu!mania's scroll speeds, only for songs of its game. The import timing window reads the text
as it changes, shows what it holds and what it leaves out, and on confirmation replaces the whole
timing the open chart edits as one undo step: the chart's own timing when it has one, the song's
shared timing otherwise. Anchors, the closing tempo and every timing event come from the import,
so stops, delays, warps and plugin timing events it does not carry are gone. The window's own note
names only the tempo, meters and offset. Notes keep their ticks, so they move
with the new tempo. osu!mania reads osu!'s `[TimingPoints]`, pasted alone or in a whole `.osu`
file.

## Song import and export

A plugin can read and write whole songs in other programs' formats. `song_formats` lists them,
each a `SongFormat`: a name, its extensions, and `companions`, files it keeps beside the song's
main file. `import_song` and `export_song` convert bytes to a song of the plugin's game and back.

**Import.** The bytes are untrusted. Charter offers every plugin's formats, matches the chosen
file's extension case-insensitively, and reads each companion named by any format from the same
folder, handing them to `import_song` by name. Formats may share an extension, as one file read the
ways different games play it; when more than one matches, the editor asks which format the file is.
The result is an `ImportedSong`: the document and its `left_out` list. The imported song opens as
an unsaved new song, after the usual question about unsaved changes.

**Export.** Only the open song's own plugin exports it. The chosen path's extension picks the
format, with the same question when several match; when none matches, the first format is used and
the path takes its first extension. `export_song` receives the validated document and how long the
audio lasts, when it has loaded. It returns an `ExportedSong`:

- `bytes`, the main file;
- `file_name`, a name for the main file that replaces the chosen one, as a format that keeps a
  song as a folder needs;
- `beside`, generated files to write next to it;
- `copies`, the song's own resources to copy in under names of the plugin's choosing, each a
  `SongResource`;
- `left_out`, what the export could not carry.

| `SongResource` | What the host writes |
|---|---|
| `Audio` | The song's audio file, copied |
| `M4aAudio` | The song's audio as M4A: AAC in MP4 copied; AAC or MP3 in another container remuxed without re-encoding; any other codec encoded as AAC at 320 kbps |
| `Artwork` | The song's artwork file, copied |
| `SquareArtwork { side }` | The artwork, PNG or JPEG, fitted inside a transparent `side`×`side` PNG, centred with padding rather than cropped |

Names in `SongFormat::companions`, `ExportedSong::file_name`, `beside` and `copies`, and the keys
handed to `import_song`, are `FileName`s. A `FileName` refuses empty names, `.` or `..`,
separators, NUL and `:`, so the host joins only one component onto the chosen folder.

The host writes the files and answers when they are written; one export runs at a time. See
[Sessions](session.md#export).

### Loss reports

Every import and export returns `left_out`, a list of plain-language descriptions of what the
conversion dropped or changed. Charter shows it in the message that announces the result:
"Imported … as a … song, leaving out …" or "Exported … to …, leaving out …". An export adds its
own entries for resources it could not copy because the song has no audio or artwork file chosen.

The requirement is that a same-format round trip preserves the format's data by value and produces
an empty loss report. Same-format fidelity and complete loss reports are requirements, not
guarantees of every current adapter: each adapter's tests pin down the losses it reports, and an
unreported loss is a bug in that adapter. See
[export loss reporting](research/topics/export-loss-reporting.md).

## Built-in rulesets

| Ruleset | Namespace | Kinds | Timing | Chart settings |
|---|---|---|---|---|
| StepMania | `sm` | `tap`, `hold`, `roll`, `mine`, `lift`, `fake`, `sm.auto_keysound` | Anchors, tempo, every core event kind, `sm.tickcount`, `sm.combo`, `sm.speed`, `sm.scroll`, `sm.fake` | `style`, `difficulty`, `meter`, `description` |
| Tap Tap Revenge | `ttr` | `tap`, `hold`, `ttr.shake`, `ttr.slice`, `ttr.mega_tap` | Anchors, tempo, `time_signature` | `difficulty` and `theme`, optional |
| osu!mania | `osu_mania` | `tap`, `hold` | Anchors, tempo, `time_signature` over 4, `osu_mania.scroll_speed` | `hp`, `od` |

### StepMania

A chart's style fixes its lane count, taken from StepMania's own steps-type table. Routine styles,
where two players share the panels, get a full set per player, player 1 first. Timing covers
everything StepMania 5 interprets, with its scroll and combo segments carried as `sm.*` events.
`sm.tickcount` accepts 0 through 48 hold ticks per beat; a song with another count is refused when
read.

StepMania offers no difficulties, text settings, note changes, timing format or song formats yet.
Charter neither imports nor exports `.sm` or `.ssc` files; the [format](format.md#numbers)
records how such an adapter is to treat StepMania's negative and zero values.

### Tap Tap Revenge

A Tap Tap Revenge chart has 3, 4 or 5 lanes, and the charts of one song may differ, as the game's
`columnCountPerLevel` lets each level have its own. A shake or slice sits in the lane of its
direction: left is lane 0 and right the last lane, and a down shake takes the middle lane, or both
middle lanes with four. Slices go left or right only. A mega tap covers every lane. Shakes, slices
and mega taps are gestures that take no column, so each may share its lane with a tap or hold at
one instant, as the format leaves a ruleset's own kinds to it; two of them on one lane at once are
refused. Notes scroll at a constant speed, so a tempo change moves only the beat grid; stops,
delays and warps have no meaning here.

The plugin reads and writes the game's [`.ttr2_track`](research/formats/ttr2_track.md) and the
Editor on Fire MIDI files MidiToTTR converts, both through one model of the game's files: each
level's notes switched on and off at moments of the audio. Moments, not beats, carry over. What a
key means is the theme's choice, so each format is offered once for each game:

| Format | 61 and 63 | 65 |
|---|---|---|
| Tap Tap Revenge track | Left and right shakes | Down shake |
| Tap Tap Revenge: Tour track | Left and right slices | Mega tap, the big note |
| Tap Tap Revenge track, custom tap theme | Taps in the left and right columns | Tap in the middle column |
| Editor on Fire MIDI | Left and right shakes | Down shake |
| Tap Tap Reloaded MIDI | None | Mega tap, on the level's key 4 |

The track formats take the extension `ttr2_track` and the companion `info.plist`; the MIDI formats
take `mid` and `midi`. An imported track's audio is `audio.m4a` and a MIDI song's `guitar.ogg`, as
the game and Editor on Fire keep them beside the chart.

**Import.** A level becomes a chart of its difficulty with the columns `info.plist` gives it, three
without one. Three lanes take keys 60, 62 and 64 as taps, or holds when held over 0.15 seconds,
and 61, 63 and 65 as the table says; four or five take keys from 60 up, left to right. A note goes
to the tick nearest its moment, the earlier on a tie. A track's import takes the title, artist,
genre and themes from its `info.plist` too, as the game shows them. The import leaves out, saying
so, notes landing on a lane and tick a note of the same kind already takes, levels other than the
four or a second of one, keys a level has no place for, tempo changes after the last note or on
the tick of a later one, and an `info.plist` column count other than 3, 4 or 5. A file is read
with a cap of 2<sup>20</sup> notes across its levels, so a hostile file whose lists share entries
cannot make reading take unbounded time. A file with none of the four levels is refused.

The hold threshold is the themes' `tapAndHoldThresholdDuration` with the game's short-holds option
on. With it off, most themes hold from 1 second, and the TTRDJ and Tour themes set none; charter
uses 0.15 seconds throughout.

**Track export.** A track export writes `taptrack.ttr2_track` directly in the selected file's
parent folder, ignoring its selected filename, and an `info.plist` beside it with the title,
artist, genre, levels, their columns and themes and how long the audio lasts. The audio goes in as
`audio.m4a` (`M4aAudio`). PNG or JPEG artwork becomes `artwork.png` on an 80×80 transparent canvas
and `artwork@2x.png` on a 160×160 canvas (`SquareArtwork`).

Charter probes the source codec rather than trusting its extension. ffmpeg runs from the path
chosen under Settings > Sounds or from the `PATH`. If conversion needs ffmpeg and neither runs, the
export says so; Settings offers installation help, including verified downloads on Windows and
macOS. The host does not create a named track folder and can replace files under the fixed export
names, so the user must choose a file inside a separate, empty track folder. Imported back with
that `info.plist`, the supported game data returns, subject to conversion losses. A theme
dependency uses the fixed `Themes/` folder; export refuses a theme whose `{theme}.ttrTheme` file
name has a separator.

**What export leaves out.** Export fails with no chart that is Easy, Medium, Hard or Extreme.
Otherwise it writes a kind the chosen game plays as another, such as a slice in a Tap Tap Revenge
track, as that one, and says so. The main losses it reports are:

- charts of no level, and a second chart of one level;
- shakes, slices and mega taps in four or five lanes, whose levels have keys for their columns
  alone;
- section and bookmark markers;
- the preview;
- holds of 0.15 seconds or less, which the game plays as taps;
- time signatures over other than a quarter note;
- artwork that is neither PNG nor JPEG;
- in a track, a meter other than 4, which a `.ttr2_track` does not hold, and how long the audio
  lasts, when the audio has not loaded;
- layer names, order, colours, visibility and locks, counted as "(N layers across M charts)".

In MIDI it also leaves out the artist, genre, artwork and themes, and levels of four or five
lanes, which this adapter's MIDI layout does not represent. The report names each kind of loss
once, with "(N times)" when it happened more than once. The adapter's tests pin down the full
list.

Layers are merged: every note exports whatever its layer, view or lock. As
[Layers](layers.md#in-the-file) explains, a game export is not a complete backup of the charter
document.

`plist` reads and writes the property list and `midly` the MIDI file; the plugin walks the
archive's fixed shape itself, since the keyed-archive crates decode by unbounded recursion and none
writes custom classes. A MIDI file has one tempo map, the first level's, and starts at the audio's
start, so export leads in with a tempo that puts the song's first beat on a whole MIDI beat;
imported back, the song's grid starts at the audio's start.

### osu!mania

A chart's lane count is its key count: 1 to 10, or an even count up to 20, which osu!lazer splits
across two stages. HP and OD are decimals from 0 to 10, and new charts get 5 for both. A chart may
carry its own timing, as osu! stores timing per beatmap. Timing keeps meters over 4 and osu!'s
scroll speeds, multipliers above 0, as `osu_mania.scroll_speed` events.

osu!mania reads timing from osu!'s `[TimingPoints]`: each red line becomes a constant-tempo
section starting at its moment, placed on the nearest tick (halves away from zero), and the
sections become anchors with time signatures where the meter changes or a section starts partway
through a bar. Green lines become scroll speeds, set to `-100 / beatLength` and reset to 1 at each
red line without one, only when the song is an osu!mania song; any other song's import leaves them
out and says so. The import also leaves out, saying so, red lines that land on the tick of a later
one, and volumes, hit sounds and kiai time, which are not timing. A file with no red line is
refused, as is a malformed line, by number. osu!mania offers no song
formats: charter does not read or write `.osu` notes.

## Open questions

- How a separately built plugin would load, and what stability the trait would promise then.
- A plugin hook for transforms whose meaning depends on the game, such as mirroring a flick.
- Whether rulesets should compare `ruleset.version` and migrate their own data.
- Whether importers should keep rounded originals in `ext`, as the [format](format.md#off-grid-sources)
  intends.
