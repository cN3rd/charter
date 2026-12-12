---
type: Design Topic
title: Wide layouts
description: Keyboard mapping and viewport layout for charts with more than ten lanes.
tags: [topic, ux, input, open]
status: draft
---

# Wide layouts

How should Charter bind keys and lay out the notefield when a ruleset has more than ten lanes?

## Observed

- [StepMania](../editors/stepmania.md)'s default mapping exposes columns `1` through `0`, and its
  own documentation notes that this becomes awkward above ten columns; rolls require Shift and Alt
  and Shift are heavily overloaded.
- [ArrowVortex](../editors/arrowvortex.md) uses digits `1`–`0` and reaches doubles by holding Alt
  to offset into the second side.
- [Quaver](../editors/quaver.md) uses home-row bindings instead: 4K `D F J K`, 7K
  `S D F Space J K L`.

Ten is not a game limit — it is simply the number of top-row digit keys.

## Current Charter behavior

Built-in rulesets already model layouts wider than ten lanes (`charter-osu-mania` supports up to
20K two-stage layouts and `charter-stepmania` includes doubles/wide styles), but editing
ergonomics above ten lanes are not yet solved:

- **Keyboard input (`charter-ui/src/keys.rs`):** `LANE_KEYS` maps only top-row digits `1`–`0` to
  lanes 1–10. Lanes above 10 can currently be edited with the mouse (`Ctrl`+click/drag), not via
  dedicated keyboard shortcuts.
- **Viewport layout (`charter-ui/src/notefield/mod.rs`):** when horizontal space is tight,
  `Columns::laid_out` shrinks the timing gutter (`160` to `72` pt), drops the waveform (`64` pt),
  narrows lanes down to `LANE_FLOOR_W = 4.0` pt, and yields further without horizontal scrolling
  (marked in source as a deferred `ponytail:` simplification).

## Open options

- Digit keys with a modifier for the second half, as ArrowVortex does
- Home-row or per-ruleset generated lane bindings, as Quaver does
- Chorded entry
- Horizontal scrolling / lane-width floor for wide charts alongside mouse or remappable keyboard
  entry

## Evidence

The awkwardness of `1`–`0` above ten columns is **observed** and documented by StepMania itself.
Earlier research stated Charter "must not inherit" it — a design goal rather than an implemented
guarantee. Related: [shortcuts](shortcuts.md).
