---
type: Open Decision
title: Target audience
description: Which charting community Charter serves first, given that multi-game support is the stated goal.
tags: [topic, scope, product, open]
status: draft
---

# Target audience

Multi-game charting is the project's stated goal, but which community's workflow drives early
priorities?

## Observed

The surveyed communities have materially different workflow needs:

| Community | Distinguishing need |
|---|---|
| DDR/ITG pad | Panel layouts, foot-pattern transforms, stream generation |
| Etterna keyboard | Dense keyboard charts, difficulty calibration |
| osu!mania | Keysounds, hitsounds, per-object samples |
| Quaver | Scroll velocity, timing groups, layers |
| Clone Hero / RB | HOPO, taps, sustains, separate instrument domains |
| Pack authors | Batch operations across many files, format conversion |

Every surveyed tool serves one of these well; none serves all of them.

## Current repository coverage

Charter currently ships three built-in ruleset plugins (`charter-stepmania`, `charter-ttr` and
`charter-osu-mania`), with complete song import/export implemented first for Tap Tap Revenge
(`.ttr2_track` and EOF/TTR `.mid`) and timing-only import for `.osu` (see
[Ruleset plugins](../../rulesets.md)). That reflects what has been built so far, not a settled
long-term product ordering across communities.

## Open decision

Which community comes next — and drives [primary format](primary-format.md),
[note type model](note-type-model.md), [wide layouts](wide-layouts.md) and
[guitar format support](guitar-format-support.md) — remains open.

## Evidence

Explicitly unresolved. Earlier research called Etterna a target community "until charters validate
workflow", which is **inferred** from repository scope rather than direct user validation.
