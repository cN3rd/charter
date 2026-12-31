---
type: Guide
title: Settings
description: Every page and setting of the settings window, and how settings are kept between runs.
tags: [guide, settings]
status: draft
---

# Settings

**Edit > Settings…**, Ctrl+Comma or the gear at the right of the transport opens the settings
window. Changes take effect at once and are remembered between runs. **Find a setting**, over the
pages, lists every setting whose name holds what you type under the page it is on, the matching
part in bold, and dims the pages with none; pick one to open its page with the setting marked.
**Restore defaults…**, at the bottom of the window, asks before resetting every setting on every
page, and Cancel or Escape in that confirmation leaves them as they were;
the latency calibration, the recent songs and whether ffmpeg installation help was already
offered survive a reset.

The window is modeless: opening it does not stop you editing the chart behind it, and lane keys
still place notes as long as no text field has the keyboard.

## Editing

![The Editing page: move on a snap after placing a note, keep notes where they sound when a BPM changes, default snap and default zoom](images/settings-editing.png)

| Setting | What it does | Range |
|---|---|---|
| Move on a snap after placing a note | Once the lane keys that placed a note come up, the cursor moves one snap on. | on to start |
| Keep notes where they sound when a BPM changes | Off, the notes a changed BPM times stay on their beats and move with the grid. See [Timing](timing.md#offset-and-timing-points). | on to start |
| Default snap | The snap a song opens on. | 16th to start |
| Default zoom | How close the notefield opens. | 12.5% to 1250% |

## Display

| Setting | What it does | Range |
|---|---|---|
| Interface size | How large the whole window draws. | 75% to 200% |
| Notefield | Which way notes travel past the now line: vertically up or down, horizontally left or right. | up to start |
| Waveform | The song's audio in a strip beside the lanes. | on to start |
| Frequencies | The strip shows how loud each pitch is instead of the waveform. Needs Waveform on. | off to start |
| Minimap | The whole chart in a strip beside the notefield. | on to start |

Grid lines follow the active snap, changed with Left and Right or the transport's snap arrows.
The lane width is not a setting here but the transport's **Lane width** field, kept between runs
like the rest.
There is no separate grid-density setting.

## Sounds

![The Sounds page: note ticks, note tick sound, tuned lanes, metronome, metronome follows the grid and keep pitch](images/settings-sounds.png)

| Setting | What it does |
|---|---|
| Note ticks, Note tick sound | A sound on every note as it passes, and which: a click, a beep, or one of four hit sounds. |
| Tuned lanes | Each lane's tick at a pitch of its own, lowest on the left, a whole tone apart and an octave at most across. |
| Metronome, Metronome sound | A click on every beat, accented on each measure's first, in one of nine sounds, each with a preview. |
| Metronome follows the grid | In the timing window, a click on every grid line, the ones between beats quieter. |
| Keep pitch at other speeds | Audio played from 10% to 200% of its speed keeps its pitch. |

![The rest of the Sounds page: the metronome sound and the latency row](images/settings-sounds-2.png)

![The end of the Sounds page: alternate speed, snippet length, the four volumes and the ffmpeg binary](images/settings-sounds-3.png)

| Setting | What it does | Range |
|---|---|---|
| Latency | Calibrate… measures the audio and input latency. See [Listening](listening.md#latency). | -500 to +500 ms |
| Alternate speed | The speed R switches to in the timing window, to hear flams. | 10% to 400%, 60% to start |
| Snippet length | How much Q and W play before and after the cursor. | 50 to 1000 ms, 200 to start |
| Music, Note tick and Metronome volume | One level each. | 0% to 100% |
| Subdivision volume | The clicks between beats, as a share of the metronome's. | 0% to 100%, 50% to start |
| FFmpeg binary | The ffmpeg used when exporting Tap Tap Revenge audio. Leave it empty to use the `PATH`, or pick one with Choose FFmpeg. Charter shows the binary it found, or says that none runs. | |
| Beat This! binary | The external `beatthis-cli` executable used by Timing > Find timing with Beat This!…. Leave it empty to look beside `charter`, in its data folder, and on the `PATH`, pick one with Choose Beat This!, or download a checksum-checked GitHub release with Install Beat This!. | |
| Mapperatorinator binary | The external `timingator-cli` executable used by Timing > Find timing with Mapperatorinator…. Leave it empty to look beside `charter`, in its data folder, and on the `PATH`, pick one with Choose Mapperatorinator, or download a checksum-checked GitHub release with Install Mapperatorinator. | |

When no ffmpeg runs at first start, charter offers installation help once; the Install help
button beside the path stays available while ffmpeg is missing. On Windows it can download a
release build from gyan.dev, on macOS from ffmpeg.martin-riedl.de, checking the published
SHA-256 before keeping just the executable in its data folder. It shows progress and reports
failures without changing your path. On Linux the dialog shows, and can copy, a command for a
package manager it finds on the `PATH`. On other systems, install ffmpeg yourself and name it
here if it lives outside the `PATH`.

## Autosave

![The Autosave page: autosave unsaved changes, wait before saving, the data folder, snapshots in a folder, snapshots beside the song, and how often and how many](images/settings-autosave.png)

| Setting | What it does | Range |
|---|---|---|
| Autosave unsaved changes, Wait before saving | Keeps unsaved changes where the next start finds them. | 5 to 600 s, 30 to start |
| Snapshots in a folder, Snapshot folder | Dated copies of a changed song, each song in a folder of its own. | off to start |
| Snapshots beside the song | The same copies in an `autosaves` folder beside the song's file. | off to start |
| Snapshot every | How often a changed song is copied. | 1 to 120 min, 5 to start |
| Snapshots kept | How many copies each folder keeps. | 1 to 500, 20 to start |

The page also names charter's data folder. [Files and recovery](files.md) explains what each of
these protects you from.

## How settings are kept

Changes apply at once; the window's footer says where they are saved. Only what you changed is
written, to `app.ron` in the data folder. Anything you left alone keeps
following its default, so a later version that revises that default picks the new value up
quietly. A saved number outside a setting's range is brought to the nearest end when it is read,
and a setting that cannot be read at all takes its default without disturbing the others.
Older `grid` and `sixteenths` preferences are ignored without changing your saved default snap.
