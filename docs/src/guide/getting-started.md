---
type: Guide
title: Getting started
description: Installing charter, opening a song, and what every part of the editor window is for.
tags: [guide, install]
status: draft
---

# Getting started

## Installing

Builds for 64-bit Linux and Windows are on the project's
[releases page](https://github.com/cN3rd/charter/releases), one for every change to the main
branch. Download `charter-<version>-linux-x86_64.tar.gz` or `charter-<version>-windows-x86_64.zip`,
unpack it anywhere and run `charter` or `charter.exe`. There is no installer, and the program needs
no files beside it: its sounds and fonts are built in. The `licenses` folder holds the licences of
everything it includes.

Two features need more than that:

- [ffmpeg](https://ffmpeg.org) converts the audio when you export a Tap Tap Revenge track.
  Charter checks the binary set under Settings > Sounds first, then the `PATH`. If neither runs,
  it offers help at first start: a checksum-checked release download on Windows or macOS, or a
  package manager command to copy on Linux. Settings can open that help again.
- Automatic timing uses external [`beatthis-cli`](https://github.com/cN3rd/beatthis-cli) and
  [`timingator-cli`](https://github.com/cN3rd/timingator-cli) executables. On Linux x86_64, macOS
  arm64 and Windows x86_64, charter can download checksum-checked releases after consent on first
  use or from Settings > Sounds; you can also place them beside `charter`, on the `PATH`, or choose
  their paths in Settings > Sounds. A graphics card makes Mapperatorinator usable; without one it
  can run on the processor instead, much more slowly.

To build charter yourself, install Rust, and on Linux `clang`, `mold` and the ALSA headers
(`libasound2-dev` on Debian and Ubuntu), then run `cargo run --release -p charter-app` in a clone
of the repository. [Packaging](../packaging.md) covers release builds.

## The first screen

With no song open, charter shows its songs page. The songs you opened last show as cards under
**Recent**, with a search over their names; **Start something new** lists the ways to start, each
with its shortcut. The bar along the bottom offers the demo song, import, open and a new song
whichever tab is showing, and the navigation down the left opens this guide and the settings.

![The songs page: navigation down the left, a recent song as a card under the Recent tab, a search over the songs, and a bar of Demo song, Import, Open and New song along the bottom](images/welcome.png)

**Open the demo song** needs no files of its own: it is a made-up song with two charts, a tempo
change, a stop and a spell of 7/8, and it is the safest thing to try an unfamiliar command on.
Help > Open the demo song opens it again later.

Each recent song's card shows a glimpse of its first chart's opening notes under its game and
lane count, then its title, artist, charts and the folder it lives in, with the whole path on
hover. The buttons beside the tabs switch between these cards and a compact list. A song stays in
the list after a permission error or a drive that was not plugged in: its card says it can't read
the song and offers to try again. Only a file the system reports as missing drops out.

Under Windows and X11 you can also drop files on the window: a `.json` song opens it, and an
audio file starts a new song around that audio. Wayland cannot deliver dropped files to charter
yet, so there the window offers its buttons instead.

## Opening a song

| To open | Do this |
|---|---|
| A charter song | **File > Open…** (Ctrl+O), or pick it from the first screen |
| One you had open before | **File > Open recent** |
| A song named on the command line | `charter path/to/song.json` |
| A Tap Tap Revenge track or an Editor on Fire MIDI | **File > Import song…**, see [Games](games.md) |

A song opens for editing when charter has the plugin for its game. A song for a game it does not
know opens read-only, with a banner naming the plugin it needs; you can still select and copy its
notes, but not change them or its audio.

## The parts of the window

[![The charter window: menu bar, transport, song panel of cards on the left, notefield in the middle with the cursor plate beside its lanes, minimap on the right, status bar along the bottom](images/window.png)](images/window.png)

Five regions, from the top down.

### The menu bar

Six menus. Every command that has a key shows it beside its name, and a command greyed out is
one the open song cannot take right now.

| | |
|---|---|
| ![The File menu](images/menu-file.png) | **File** starts, opens, saves, imports and exports songs, and chooses the audio and artwork of the one that is open. |
| ![The Edit menu](images/menu-edit.png) | **Edit** is undo, the selection, and every edit that acts on it. Settings… sits at the bottom. |
| ![The Timing menu](images/menu-timing.png) | **Timing** moves the cursor by section, nudges the tempo and offset, and opens the timing window and the two automatic finders. |
| ![The View menu](images/menu-view.png) | **View** hides the song panel, tints notes by layer, and changes the zoom and snap. |
| ![The Playback menu](images/menu-playback.png) | **Playback** plays, changes the speed, and turns the metronome and note ticks on and off. |
| ![The Help menu](images/menu-help.png) | **Help** is the shortcut list, the demo song and the About window. |

F1 opens the shortcut list at any time, with a filter box;
[Keyboard shortcuts](shortcuts.md) is the same list on a page. Help > About charter gives the
version, the source commit and, for CI builds, the prerelease tag (such as `ci-42`). Include that
line in bug reports. The window also gives the licence and credits:

![The About charter window: version, a one-line description, the licence, links to the guide, source, releases and issue tracker, and the credits](images/about.png)

### The transport

- The **readout** is where the cursor is, twice over: `064:0:000` is measure 64, beat 0, tick 0,
  and `01:53.801` under it is the same place in the audio. It keeps one width as the cursor
  moves.
- Play is the coral button, green while the song plays; the buttons either side jump to the start
  and the end.
- Each field after that wears its function's colour on its label. **BPM** is the tempo in force
  at the cursor, not the song's average, and **Signature** the meter there.
- **Snap** `1/16` is how far one press of Up or Down moves the cursor. The arrows beside it, and
  the Left and Right keys, make it coarser or finer. The notefield grid follows the snap.
- **Speed** and **Zoom** change how the song plays and how close the notefield sits. Neither
  touches the chart.
- **Lane width** is `auto` while the lanes share the room the notefield has. Its − and +, or
  dragging the edge of a lane's numbered key above the notefield, give every lane a width of your
  own, kept between sessions; double-click the value or that edge to go back to `auto`.
- **Click**, **Ticks**, **Tuned** and **Spectrum** turn the metronome, note ticks, a pitch per
  lane and the frequencies view on and off; each lights green while it is on. The volumes and the
  settings window sit at the right.

As the window narrows the transport folds rather than squeezes: the listening toggles keep only
their icons below 1440 points of width, the signature joins the BPM label below 1260, speed,
zoom and lane width go below 1180, and snap below 900. The menus still have all of them.

### The song panel

Everything about the song that is not a note: its title and audio, its charts, its layers, its
timing and its markers. Ctrl+\\ folds it away when you want the room.
[Charting](charting.md#the-song-panel) goes through it section by section.

### The notefield

The middle of the window, and where the chart actually is.

![The notefield: the measure ruler, the audio strip with a tempo across both, four lanes of notes under their coral keys, the cursor line and the cursor plate beside the lanes](images/notefield.png)

Above it, the chart's name and lane count, in the coral that marks the chart you are editing; its
lanes carry coral numbered keys and a coral rule along their top. From left to right: the
**ruler** (Bar) with measure numbers, the **audio** strip, and then the **lanes**. Sections,
bookmarks and timing points draw their lines across them all, and are named on the audio strip:
sections in green tags, bookmarks in lilac and tempos in yellow above their line. The coral line across all of them is the cursor, with a dot on
the ruler to drag it by; beside the lanes, where there is room, a coral plate says where the
cursor is and a card under it gives the section, tempo and layer there and how many notes are
selected. Time runs downward to start with, so the notes
below the cursor come later in the song; the Display settings can turn the notefield the other
way up, or on its side.

The **minimap** down the right edge shows the whole chart at once, its notes by lane and its
sections as green lines. Click or drag it to jump.

![The minimap, showing the whole chart with its sections marked](images/minimap.png)

### The status bar

![The status bar: playing state, audio state and the active layer, then song timing and the editing state at the right](images/statusbar.png)

Whether the song is playing, whether its audio is ready, which layer new notes go on, how many
notes are selected, and a reminder of the keys that place notes; at the right, whether the chart uses the song's timing or its own and
whether the song can be edited at all. Click the layer name to switch layers.

Messages appear over the notefield rather than in the status bar, each with a button to dismiss
it:

![A message over the notefield saying a file did not open, with a dismiss button](images/message.png)

## Starting a song of your own

**File > New song…** (Ctrl+N) asks for the game first, because the game decides what the rest of
the dialog offers.

![The New song dialog on the StepMania tab: game, style, title, artist, audio and a list of charts](images/new-song.png)

- **StepMania** asks for a style, from dance-single to pump-double, and you name each chart.
- **Tap Tap Revenge** asks for a lane count and which of its four levels to make, with presets
  for the usual sets.

![The New song dialog on the Tap Tap Revenge tab, with a lane count and checkboxes for Easy, Medium, Hard and Extreme](images/new-song-ttr.png)

- **osu!mania** asks for a key count.

The title and artist fill themselves in from the audio file's tags. The audio can be dropped on
the dialog, chosen with its button, or left until later.

A new song starts at 120 BPM in 4/4 with no notes, and lives only in memory until you save it.
**Save** (Ctrl+S) the first time asks where, and turns the song into a folder: choosing `Anthem`
writes `Anthem/Anthem.json` with a copy of the audio beside it.

Next: [your first chart](first-chart.md), start to finish.
