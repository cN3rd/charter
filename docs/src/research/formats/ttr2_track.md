---
type: Format
title: .ttr2_track
description: Tap Tap Revenge's track archive of per-level note events timed in seconds, theme key mappings and EOF MIDI conventions.
tags: [format, ttr, midi, eof]
status: draft
sources:
  - id: midi-to-taptrack
    resource: https://github.com/Arktisfox/MidiToTaptrack
    title: MidiToTaptrack (MidiToTTR and TTRToMidi)
---

# .ttr2_track

The chart file of a Tap Tap Revenge track, reverse-engineered from official apps, DLC, custom
tracks, 127 examined themes, and `MidiToTaptrack`.[^midi-to-taptrack] Charter's `charter-ttr`
plugin implements full import and export for both `.ttr2_track` and the EOF/Tap Tap Reloaded MIDI
conventions below (see [Ruleset plugins](../../rulesets.md)).

A `.ttr2_track` sits in a `.track` folder beside `info.plist` (title, levels, theme and column
counts), `audio.m4a` and artwork. When exporting a song that has PNG or JPEG artwork, Charter
writes both `artwork.png` and `artwork@2x.png`.

## Shape

A property list — binary in the game's own tracks and XML in many custom ones — holding an
`NSKeyedArchiver` archive. XML encodes references as a dictionary holding only `CF$UID`; binary
plists use a UID. The root is an `NSMutableDictionary` mapping each level number to a
`KBMidiFile`:

| Level | Name |
|---|---|
| 0 | Kids |
| 1 to 4 | Easy, Medium, Hard, Extreme |

A single-level track may number its level differently from `info.plist`: Muse's DLC tracks store
theirs under 0 or 4 while `availableDifficultyLevels` advertises 3, and the game plays it
according to `info.plist`.

Each `KBMidiFile` holds:

- `title`, `copyrightInfo` (artist), `timeDivision`, `exactTempo`, `trackID`
- `rawData` (the source MIDI file in official tracks; empty in custom ones)
- `tempoChanges` (`KBMidiTempoMap` entries of `startTime` in seconds and `tempo` in BPM)
- `tracks`: track 0 holds text events (`TITLE:`, `ARTIST:` and `ID:`, with or without a space
  after the colon); track 1 holds note events.

Each `KBMidiEvent` holds `type` (`0` note-on, `1` note-off, `2` text), `note`, `velocity` (`0` on
a note-on also switches it off), `channel`, `time` in seconds and `timeInQuarterNotes`. The game
plays notes at `time`, so `tempoChanges` affects only the rendered beat grid.

## Notes and theme key mappings

The game assigns no fixed meaning to MIDI key numbers: each theme's Lua `theme.cfg` adds columns,
each claiming a key (`claimedNote`) and, for a shake, a direction (`claimedNoteTapType`: `1`
left, `2` up/down, `3` right). `numCols` from `columnCountPerLevel` in `info.plist` selects the
layout:

| Columns | Keys |
|---|---|
| 4 or 5 | 60 upward, left to right, in every theme examined (official Metallica, `-4ln` custom themes and Muse) |
| 3 | 60, 62 and 64 are left, middle and right columns; 61, 63 and 65 depend on the theme |

Across 127 examined themes (official apps, custom DLC and Tap Tap Revenge 4), the 3-column side
and middle keys (61, 63, 65) fall into four families:

| Family | Keys 61, 63, 65 | Observed themes |
|---|---|---|
| Shakes | Left, right and up-and-down shakes (gestures taking no column) | TTRDJ, official Metallica and album themes, official boss themes |
| Tour | Slices left and right; middle note drawn as a full-width big-note bar | DeltaHeavy (the one theme with `targetEngineVersion` 5000 and `explicitTapSize`) |
| Extra taps | Separate columns terminating at 60, 64 and 62 with no hold sprite (taps that cannot be held) | MCR, Paramore, BFMV, AfterTheBurial, AllThatRemains, AsILayDying, BDM2, BlackDahliaMurder, Blessthefall, Buckethead, ChildrenOfBodom2, Dragonforce, Megadeth, ScarSymmetry, KillswitchEngage, Warmen, ProtestTheHero, Underoath |
| Taps only | Unclaimed, so unplayed | 30stm, BMTH, Slipknot and 16 others |

Observed exceptions across tracks:

- **Boss themes (4 columns):** NirvanaBoss and NickelbackBoss use keys 60–63; LGGBoss uses 60,
  62, 64 and 66 alongside shakes.
- **Unclaimed key:** key 59 appears in one LoveGame level and is claimed by no theme.
- **Tap Tap Reloaded tracks (`ttmr-*`):** single level numbered 1 or 4 regardless of `info.plist`;
  one track shifts its columns up an octave to keys 96, 98 and 100.
- **Hold threshold:** a note held longer than `tapAndHoldThresholdDuration` becomes a hold —
  `0.15` s with the game's short-holds option enabled, `1` s otherwise (and the game's own
  default for TTRDJ and Tour themes, which omit the setting). Charter uses `0.15` s and reports
  exported holds at or below `0.15` s in `left_out`.
- **Coincident notes:** a tap and a same-side shake frequently share a moment (4,183 occurrences
  across 45 tracks) because shakes occupy no column. Some charts also repeat the same key at one
  moment (336 occurrences across 64 tracks).

## EOF MIDI

`MidiToTTR` converts an Editor on Fire MIDI file's `PART GUITAR` track: Easy uses keys 60–71,
Medium +12, Hard +24 and Extreme +36 (matching Rock Band difficulty octaves).

- **Standard layout:** EOF lanes 1–6 map to left tap, left side, middle tap, right side, right
  tap and middle note.
- **Tap Tap Reloaded layout** (for the newer game of that name, not the older Metallica release):
  maps left, middle and right taps to offsets 0, 1 and 2, and the big/middle note to offset 4.
- Tick times count from audio start; EOF's MIDI delay is not applied.

## Observed tool bugs

- `MidiToTTR`'s keyed archiver keys objects by `RuntimeHelpers.GetHashCode`, which is not unique,
  allowing two distinct events to collapse into one (observed on a 1,480-note level where a
  note-on was lost and a note-off repeated in its place).
- `MidiToTTR` parses a title only after `TITLE: ` with a trailing space, so tracks writing
  `TITLE:sudo` import without a title.

[^midi-to-taptrack]: [MidiToTaptrack (MidiToTTR and TTRToMidi)](https://github.com/Arktisfox/MidiToTaptrack)
