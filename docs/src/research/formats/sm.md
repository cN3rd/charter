---
type: Format
title: .sm
description: StepMania MSD-style tag format with song-level timing and 48-row/beat track note data.
resource: https://raw.githubusercontent.com/stepmania/stepmania/5_1-new/src/NotesLoaderSM.cpp
tags: [format, stepmania]
status: draft
---

# .sm

Profiled from `stepmania/stepmania` `5_1-new` (`NotesLoaderSM.cpp`).

## Structure

MSD-style tag format carrying metadata, assets, `#OFFSET`, `#BPMS`, stops/freezes, newer timing
fields, keysounds, attacks and one or more chart blocks.

Notes are stored as track/row data (`ROWS_PER_BEAT = 48`) using StepMania's note symbols: `0`
empty, `1` tap, `2` hold head, `4` roll head, `M` mine, `L` lift, `A` attack, `K` auto-keysound,
`F` fake.

Timing is song-level rather than per-chart — the main limitation that motivated [`.ssc`](ssc.md).

## Current Charter support

Charter's `charter-stepmania` plugin models StepMania styles, note types, keysounds and timing,
but `.sm` file import and export are not yet implemented (see [Ruleset plugins](../../rulesets.md)).
