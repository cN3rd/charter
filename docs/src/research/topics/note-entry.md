---
type: Design Topic
title: Note entry
description: Keyboard and mouse mechanics for placing taps, mines, holds and ruleset note conversions.
tags: [topic, ux, input, open]
status: draft
---

# Note entry

What keyboard and mouse mechanics should place taps, holds and variant note types at charting
speed?

## Observed

- **[ArrowVortex](../editors/arrowvortex.md):** digits place notes immediately; holding a column
  key while moving the cursor grows a ghost hold committed on release; `Shift`+digit places a
  mine. With auto-jump enabled, releasing advances the cursor by one snap. During playback, edits
  commit immediately rather than waiting for release. Variant types (fakes, lifts, rolls) are
  reached by **converting** existing notes rather than dedicated entry keys.
- **[StepMania](../editors/stepmania.md):** column digits, `Shift` for rolls, `n`/`m` to cycle
  tap types.
- **[osu!mania](../editors/osu.md):** separate Select, Note and Hold tools; holds placed by
  dragging.
- **[Quaver](../editors/quaver.md):** `PlaceNoteAtLane1..10` with long-note-on-hold behaviour.

Auto-jump-to-next-snap changes entry from "place, move, place" into one repeated keystroke — a
throughput difference rather than a cosmetic preference.

## Current Charter behavior

Charter combines ArrowVortex's modeless keyboard entry (with release-triggered auto-jump and
paused hold-stretching) with osu!-style `Ctrl`-drag mouse placement and plugin-defined note
conversions on selection (currently provided by `charter-ttr`; `charter-stepmania` and
`charter-osu-mania` define none yet). Lane keys also work during playback, placing on the
latency-compensated nearest snap line and growing held taps (see
[live recording](live-recording.md)). For the exact bindings and gesture rules, see
[Charting](../../guide/charting.md), [Editing](../../editing.md) and [UI](../../ui.md).

## Open questions

- Whether rolls, lifts and fakes should get direct entry keys or stay conversion-first once
  StepMania editing matures
- Keyboard entry for lanes beyond 10 (see [wide layouts](wide-layouts.md))
- Whether shipped playback-time lane entry should expand into armed/raw-take
  [live recording](live-recording.md)

**Evidence:** editor mechanics above are **observed**; prioritising auto-jump early is
**inferred**.
