---
type: Design Topic
title: Note type model
description: Shared core note kinds plus namespaced plugin extensions versus game-specific note domains.
tags: [topic, data-model, multi-game, open]
status: draft
---

# Note type model

Can a single core enum carry note types across target games, or are extensible flags and separate
per-game domains required?

## Observed

- StepMania's vocabulary: tap, hold head, roll head, mine, lift, attack, auto-keysound, fake.
- [ArrowVortex](../editors/arrowvortex.md) adds no note types beyond StepMania's set, reaching
  variants through conversion commands rather than dedicated entry keys.
- [`.chart`](../formats/chart.md) encodes modifiers as pseudo-frets (`5` Forced, `6` Tap),
  arriving as separate note records at the same tick.
- [Editor on Fire](../editors/editor-on-fire.md) models GH/RB legacy, vocal and Rocksmith Pro
  Guitar as **separate domains**, using flags such as `EOF_NOTE_FLAG_F_HOPO`,
  `EOF_PRO_GUITAR_NOTE_FLAG_TAP` and `EOF_NOTE_EFLAG_DISJOINTED`, plus HOPO, tap, open notes,
  sliders, disjointed notes, drum cymbal/tom distinctions, phrases, vocals and lyric lines.

## Current Charter behavior

`charter-document` defines `Kind` as six shared variants (`Tap`, `Hold`, `Roll`, `Mine`, `Lift`,
`Fake`) plus `Other(Key)` for namespaced plugin kinds (`<namespace>.<name>`). Core validation
distinguishes shared from plugin-owned kinds when checking lane uniqueness, while each
`RulesetPlugin` validates and re-types its own vocabulary at the plugin boundary (for example,
`charter-ttr` uses plugin kinds for shakes, slices and big taps). See
[Chart format](../../format.md) and [Ruleset plugins](../../rulesets.md).

## Options

- One flat enum covering every kind across all games
- A core enum plus extensible plugin kinds/flags (current direction)
- Separate per-domain models sharing only a timing core

## Evidence and open questions

- **Observed / inferred:** EOF's three domains are **observed**; concluding that a single fixed
  `NoteType` enum cannot cover Clone Hero/RB is **inferred** from that breadth.
- **Unresolved:** how modifier flags and multi-domain mechanics (HOPO, sliders, drums, Rocksmith,
  vocals) would map cleanly onto `Kind::Other` and object properties if guitar-family formats
  enter scope. See [guitar format support](guitar-format-support.md) and
  [target audience](target-audience.md).