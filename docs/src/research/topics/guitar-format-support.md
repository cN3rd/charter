---
type: Open Decision
title: Guitar format support
description: Whether Clone Hero / Rock Band .chart and .mid guitar charting are real targets or only UX references.
tags: [topic, scope, formats, open]
status: draft
---

# Guitar format support

Are Clone Hero and Rock Band guitar/band formats ([`.chart`](../formats/chart.md) and guitar
[`.mid`](../formats/mid.md)) future charting targets for Charter, or only references for UX
patterns?

## Observed

- `.chart` and guitar `.mid` introduce a distinct vocabulary: HOPO, tap, open notes, sustains,
  sliders, disjointed notes, drum cymbal/tom distinctions, phrases, vocals and lyric lines.
  [Editor on Fire](../editors/editor-on-fire.md) uses three separate track domains to hold them.
- `.chart` encodes modifiers as pseudo-frets (`5` Forced, `6` Tap) at the same tick rather than
  note flags, and conventionally uses 192 ticks/beat rather than 48 rows.
- [Moonscraper](../editors/moonscraper.md)'s GHLive six-button two-row logic was explicitly
  flagged as outside a 4-panel MVP scope.

## Current Charter scope

Guitar-game charting is not implemented. Note that `charter-ttr` imports and exports Editor on
Fire's `PART GUITAR` `.mid` layout *solely as a Tap Tap Revenge authoring interchange* (see
[`.ttr2_track`](../formats/ttr2_track.md#eof-midi)); it does not implement Clone Hero or Rock
Band rulesets, `.chart`, or guitar/drum/vocal note types. Charter's default 960 ticks/beat already
divides evenly by `.chart`'s conventional 192 ticks/beat (see [row resolution](row-resolution.md)).

## Open decision

- Real import and export targets via a future ruleset plugin
- Import only
- Neither; borrow only event, section and timeline UX ideas

Answering this interacts directly with [note type model](note-type-model.md) and
[target audience](target-audience.md).

## Evidence

Explicitly unresolved.
