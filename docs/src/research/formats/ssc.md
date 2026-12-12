---
type: Format
title: .ssc
description: StepMania MSD5 successor to .sm with per-chart timing and SM5 timing/gimmick segments.
resource: https://raw.githubusercontent.com/stepmania/stepmania/5_1-new/Docs/SimfileFormats/ssc_msd5.txt
tags: [format, stepmania, timing]
status: draft
sources:
  - id: ssc-spec
    resource: https://raw.githubusercontent.com/stepmania/stepmania/5_1-new/Docs/SimfileFormats/ssc_msd5.txt
    title: ssc_msd5.txt
  - id: ssc-changelog
    resource: https://raw.githubusercontent.com/stepmania/stepmania/5_1-new/Docs/Changelog_SSCformat.txt
    title: SSC format changelog
---

# .ssc

Profiled from `stepmania/stepmania` `5_1-new` (`ssc_msd5.txt` and `Changelog_SSCformat.txt`).[^ssc-spec][^ssc-changelog]

## Structure

MSD5 successor to [`.sm`](sm.md) with repeated `#NOTEDATA` sections and **per-chart timing**.

Models `#OFFSET`, `#BPMS`, `#STOPS`, `#DELAYS`, `#TIMESIGNATURES`, `#TICKCOUNTS`, `#COMBOS`,
`#SPEEDS`, `#SCROLLS`, `#FAKES`, `#LABELS`, attacks, display BPM and warps.

Among the surveyed formats, `.ssc` has the broadest timing-segment vocabulary. Supporting it
requires handling non-bijective timing: warps skip beat spans instantaneously, while stops and
delays pause time (see [audio timing physics](../constraints/audio-timing-physics.md)).

## Current Charter support

Charter's core format models per-chart timing, stops, delays, warps, time signatures and labels,
and `charter-stepmania` models SM5 segments (`tickcount`, `combo`, `speed`, `scroll`) in its
typed song view (`plugins/stepmania/src/lib.rs`). File import/export for `.ssc` and UI editing
for gimmick segments remain unimplemented; see [gimmick coverage](../topics/gimmick-coverage.md)
and [Ruleset plugins](../../rulesets.md).

[^ssc-spec]: [ssc_msd5.txt](https://raw.githubusercontent.com/stepmania/stepmania/5_1-new/Docs/SimfileFormats/ssc_msd5.txt)
[^ssc-changelog]: [SSC format changelog](https://raw.githubusercontent.com/stepmania/stepmania/5_1-new/Docs/Changelog_SSCformat.txt)
