---
type: Design Topic
title: Waveform rendering
description: Multi-resolution peak pyramids, disk peak caching, painter vs GPU paths and filtered waveform views.
tags: [topic, stack, rendering, audio, open]
status: draft
---

# Waveform rendering

How should Charter compute, cache and draw audio amplitude waveforms so scrubbing stays smooth at
every zoom level and across tempo changes?

## Observed

**Every surveyed editor displays a waveform.**

- **[Tempora](../editors/tempora.md):** precomputes min/max peaks per 10 samples, reuses render
  nodes instead of recreating them, and splits rendering per timing segment.
- **[Moonscraper](../editors/moonscraper.md):** queries only the tick range within camera bounds
  via binary search over sorted lists and pools timeline objects.
- **[ArrowVortex](../editors/arrowvortex.md):** offers colour schemes, luminance, shape,
  anti-aliasing, high- and low-pass filtering, and a filter overlay — treating the waveform as an
  analysis surface.
- **[osu!lazer](../editors/osu.md):** waveform comparison for timing alignment.

The common pattern is precomputed multi-resolution peaks paired with visible-range culling.

## Current Charter behavior

Charter computes a multi-resolution min/max peak pyramid on a background audio worker (cached to
disk per track) and draws it in the notefield's audio strip through `egui::Painter`, selecting a
pyramid level suited to the current zoom so draw cost stays bounded across zoom levels, tempo
changes and scroll reversal. See [Audio and playback](../../audio.md) and [UI](../../ui.md) for
cache format, block sizes and strip layout.

- **Not built:** behind-notes waveform overlay, frequency-coloured waveform, high/low-pass filtered
  waveform views, and a custom `wgpu` rendering callback.

## Open questions

- Whether `egui::Painter` waveform drawing meets 60 fps on low-end GPUs, or needs a custom `wgpu`
  `PaintCallback`
- Whether high/low-pass filtered waveform views or behind-notes overlays are needed alongside the
  spectrogram strip

## Evidence

Competitor techniques are **observed**; peak pyramids as a scalable structure are **inferred** and
now implemented. GPU rendering throughput on low-end hardware remains **unmeasured** — the same
unrun GPU spike noted in [GUI framework](gui-framework.md) and
[performance targets](performance-targets.md).
