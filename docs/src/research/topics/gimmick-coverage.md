---
type: Design Topic
title: Gimmick coverage
description: How much of the .ssc timing and gimmick vocabulary the data model preserves versus what the UI edits.
tags: [topic, scope, timing, open]
status: draft
---

# Gimmick coverage

How much of the [`.ssc`](../formats/ssc.md) timing and visual-gimmick vocabulary must Charter
model, preserve on round trip, and expose in editing UI?

## Observed

- `.ssc` models `#STOPS`, `#DELAYS`, `#TIMESIGNATURES`, `#TICKCOUNTS`, `#COMBOS`, `#SPEEDS`,
  `#SCROLLS`, `#FAKES`, `#LABELS`, attacks, display BPM and warps.
- [ArrowVortex](../editors/arrowvortex.md) exposes the full SM5 set through dialogs covering
  delays, warps, time signatures, tick counts, combo multipliers, speeds, scrolls, labels and
  attacks.
- [`.osu`](../formats/osu.md) mania represents none of mines, rolls, lifts, fakes or warps.

## Current Charter behavior

Charter currently implements the **preserve in data model, partial in editing UI** split:

- `charter-document` models per-chart timing, `Stop`, `Delay`, `Warp`, `TimeSignature` and
  namespaced `TimingKind::Other { name, value }`, with `TimingView::latest_tick_by` handling
  non-bijective timing (see [Chart format](../../format.md)).
- `charter-stepmania` (`plugins/stepmania/src/lib.rs`) defines typed StepMania 5 segments
  (`tickcount`, `combo`, `speed`, `scroll`) over extension timing events (see
  [Ruleset plugins](../../rulesets.md)).
- The UI currently edits anchors, tempo and time signatures; `.ssc` file import/export and
  dedicated editing UI for stops, delays, warps and SM5 gimmick segments are not yet implemented.

## Options

- Stops only
- Stops, delays and time signatures
- Full `.ssc` vocabulary in both model and editing UI
- Full vocabulary preserved in the data model, partial editing UI (current direction)

Preserving unsupported segments in the data model avoids silent round-trip loss without paying
the full UI cost upfront.

## Evidence and open questions

- **Constraint:** non-bijective timing (warps and stops) is the real architectural cost driver
  because it breaks simple time-to-tick inversion downstream (see
  [audio timing physics](../constraints/audio-timing-physics.md)). Charter already pays this
  constraint in `TimingView`.
- **Historical note:** earlier research leaned toward deferring SM5 gimmick UI out of an MVP as
  risk management — **asserted** scheduling, not a capability finding.
- **Unresolved:** which gimmick segments deserve dedicated editor UI and visual preview once `.sm`
  and `.ssc` file adapters exist.