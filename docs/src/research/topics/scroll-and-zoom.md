---
type: Design Topic
title: Scroll and zoom
description: Timeline view modes (time-based vs beat-based), zoom anchoring and scroll navigation ergonomics.
tags: [topic, ux, navigation, open]
status: draft
---

# Scroll and zoom

Should the notefield scroll by time, by beat, or both — and how should zoom anchoring and scroll
feel behave during precision editing?

## Observed

- **[ArrowVortex](../editors/arrowvortex.md):** offers snap scrolling and continuous scrolling,
  reverse scroll, and two view modes — C-mod (time-based) and X-mod (row-based). Also provides a
  minimap (Notes and Density modes) and jumps to beat, measure, stream start/end, selection
  start/end, and chart start/end.
- **[osu!lazer](../editors/osu.md):** zoom and drag-seeking on a waveform timeline.
- **[Moonscraper](../editors/moonscraper.md):** queries only the tick range within camera bounds
  by binary search over sorted lists.

C-mod versus X-mod is the substantive architectural distinction: whether vertical screen distance
represents seconds or beats changes how charts read across BPM changes.

## Current Charter behavior

Implemented in `charter-ui` (`crates/charter-ui/src/notefield/mod.rs`, `minimap.rs`; see
[UI](../../ui.md)):

- **Time-based view (C-mod):** vertical scale is expressed in points per second (`Zoom`: default
  `240.0` pt/s, range `30.0` to `3000.0` pt/s, step factor `1.25`).
- **Scroll direction:** supports up, down, left and right, with the notefield and overview minimap
  oriented together.
- **Navigation:** keyboard snap/measure/home/end/section jumps, mouse-wheel scrolling, and
  drag-seeking on the minimap.

## Open questions

- Whether a row-based (X-mod) view mode should sit alongside time-based scrolling
- Cursor-anchored versus centre-anchored or pointer-anchored zoom
- Whether scroll momentum and easing help or harm precision, and whether they should be
  user-controllable
- Minimap density view and stream-start/end jumps (ArrowVortex parity)

## Evidence

Competitor view modes and navigation commands are **observed**. Earlier research proposed
cursor-anchored zoom, continuous scrolling and optional momentum as requirements (**asserted**),
and explicitly left open whether momentum helps or harms precision.
