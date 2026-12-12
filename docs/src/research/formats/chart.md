---
type: Format
title: .chart
description: Clone Hero and Guitar Hero tick-based format with modifier notes encoded as pseudo-frets.
resource: https://github.com/FireFox2000000/Moonscraper-Chart-Editor
tags: [format, clone-hero]
status: draft
---

# .chart

Clone Hero / Guitar Hero text format, profiled from
[Moonscraper's source](https://github.com/FireFox2000000/Moonscraper-Chart-Editor).
This reference does not imply a Charter adapter; see [Ruleset plugins](../../rulesets.md).

## Structure

Sectioned text with `[SyncTrack]`, `[Events]` and instrument sections such as `[ExpertSingle]`,
using `ts`, `b`, `e` and `a` events.

- **Notes:** `N <fret> <length>`. Fret `5` encodes `Forced` and fret `6` encodes `Tap`, so note
  modifiers arrive as pseudo-notes at the same tick rather than as attributes on a note.
- **Resolution:** configurable, conventionally **192 ticks/beat** (see
  [Charter's time-base rationale](../../format.md#time-base)).
- **Parser requirement:** note/modifier order within a tick must not affect the result.
  Moonscraper batches notes and applies modifiers in a second pass; that is one way to satisfy
  the ordering requirement, not a required parser architecture.
