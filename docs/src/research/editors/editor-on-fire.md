---
type: Editor Profile
title: Editor on Fire
description: Guitar, drum and vocal chart editor with separate track domains, real-time strum recording and raw MIDI passthrough.
resource: https://github.com/raynebc/editor-on-fire
tags: [editor, guitar-hero, rocksmith, prior-art]
status: draft
---

# Editor on Fire

Profiled from `raynebc/editor-on-fire` source snapshots. Editor on Fire (EOF) is also a common
upstream authoring tool for Tap Tap Revenge MIDI charts (see [MIDI (.mid)](../formats/mid.md) and
[Tap Tap Revenge (.ttr2_track)](../formats/ttr2_track.md)).

## Entry modes

Supports real-time "Guitar Tap/Strum" recording during playback alongside Classic, Piano Roll and
Feedback keyboard-driven step sequencing.

## Note domains

Models GH/RB legacy, vocal and Rocksmith Pro Guitar domains **separately** rather than collapsing
them into one note type. Covers HOPO, tap, open notes, sustains, sliders and disjointed notes,
drum cymbal/tom distinctions, phrases, vocals and lyric lines.

Source identifiers observed:

- Track types: `EOF_LEGACY_TRACK`, `EOF_VOCAL_TRACK`, `EOF_PRO_GUITAR_TRACK`.
- Flags: `EOF_NOTE_FLAG_F_HOPO`, `EOF_PRO_GUITAR_NOTE_FLAG_TAP`, `EOF_NOTE_EFLAG_DISJOINTED`.
- Recorded vocal pitch range: MIDI 36–84.

## Formats and passthrough

Parses and writes `.chart`, `.mid` and `.sm`. **Unknown MIDI tracks can be retained in a raw
linked list and written back on export** — a concrete prior-art precedent for lossless
passthrough of foreign track data.

## Timing and playback

Uses beat markers, literal float beat times, anchors for denominator-changing time signatures,
and external Sonic Visualiser / Vamp beat annotations.

Playback provides multi-stem mixing with mute/solo, multi-pitch metronome and claps, and speed
increments of 10% (or 25% with Ctrl).

## Domain-boundary caution

EOF stores highlight and sort flags directly inside note state. Earlier Charter research cited
this as a concrete reason to keep editor UI state out of the core document model; see
[domain model purity](../topics/domain-model-purity.md).
