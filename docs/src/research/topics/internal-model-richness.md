---
type: Design Topic
title: Internal model richness
description: How much game-specific vocabulary belongs in Charter's core model versus opaque plugin extensions.
tags: [topic, data-model, multi-game, open]
status: draft
---

# Internal model richness

How much more must Charter's internal chart model understand natively than any single target
format?

## Observed

The surveyed formats are mutually non-equivalent: StepMania row/note types, osu!mania millisecond
timing, Quaver scroll velocity and timing groups, guitar events, Tap Tap Revenge theme-defined
keys and Malody beat/effect arrays do not collapse into one equivalent data model (see
[format interoperability](../formats/interoperability.md)).

## Current Charter behavior

Charter follows a **minimal interpreted core plus opaque typed extensions** split:

- `Timing` stores anchors, a tail tempo and four core interpreted event kinds (`Stop`, `Delay`,
  `Warp`, `TimeSignature`) — the events that change tick-to-time resolution or the measure grid.
- All other game-specific timing events (`TimingKind::Other { name, value }`), note kinds
  (`Kind::Other(Key)`), marker kinds and extension maps travel by value in `charter-document` and
  are interpreted only by the owning `RulesetPlugin` (see [Chart format](../../format.md) and
  [Ruleset plugins](../../rulesets.md)).

## Options and trade-offs

- **Full union of all target formats in core:** carries game-specific concepts no other game uses
- **Minimal core + opaque plugin extensions (current direction):** keeps core free of game rules,
  while requiring plugins to re-type extensions and coordinate with core UI where needed
- **Separate per-ruleset models sharing only a timing core:** avoids cross-game compromises at the
  cost of duplicating editing infrastructure

## Evidence and open questions

- **Observed / asserted:** format non-equivalence is **observed**; earlier research asserted that
  "the internal model must be richer than any one format" (**asserted** criterion, since *how much*
  needs native core interpretation vs opaque passthrough does not follow automatically).
- **Unresolved:** whether concepts shared by several games (for example scroll-velocity multipliers
  in `.ssc`, `.osu` and `.qua`) should remain plugin extensions or ever graduate into the core
  vocabulary.