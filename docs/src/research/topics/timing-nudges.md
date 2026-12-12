---
type: Design Topic
title: Timing nudges
description: Increment sizes for fine and coarse offset and BPM adjustment during manual sync.
tags: [topic, ux, sync, timing, open]
status: draft
---

# Timing nudges

What time and tempo step sizes should keyboard and pointer nudges use during manual sync?

## Observed

| Tool | Control | Increment |
|---|---|---|
| [Tempora](../editors/tempora.md) | Ctrl-wheel on nearest point | `0.002 s` |
| Tempora | Shift-Ctrl-wheel | `0.01 s` |
| Tempora | Alt-wheel BPM | integer, Shift `+/-5`, Ctrl `+/-0.1` |
| [ArrowVortex](../editors/arrowvortex.md) | Music offset field | `0.001 s` resolution, range `-100` to `100 s` |
| ArrowVortex | First-beat controls | half beat, one beat |

Both tools expose at least two granularities: a fine step for sub-perceptual alignment and a
coarse step for audible shifts.

## Current Charter behavior

Charter's timing workstation (`charter-timing`) provides three fixed millisecond nudge steps on
focused/selected anchors — `0.1 ms` (sub-millisecond), `1 ms` (fine) and `10 ms` (coarse) — plus
grid-step moves and `0.1` / `1` BPM tail-tempo steps. For exact keybindings and controls, see
[Timing](../../guide/timing.md), [UI](../../ui.md) and [sync workstation](sync-workstation.md).

## Open questions

- Whether `0.1 ms` / `1 ms` / `10 ms` are the right fixed steps or should be user-configurable
- Whether a dedicated musical coarse offset command (ArrowVortex's half-beat / one-beat shift)
  should sit beside grid moves and millisecond nudges

## Evidence and physical caveat

Competitor increments are **observed**; suitability of default step sizes has not been validated
with charters.

Note the physical floor from [audio timing physics](../constraints/audio-timing-physics.md):
`0.1 ms`, `1 ms` and `2 ms` are all smaller than typical MP3 encoder-delay variance across
decoders. Fine nudges are useful for aligning against the decoded PCM waveform Charter plays, not
as a guarantee of identical sub-millisecond alignment across external MP3 decoders.
