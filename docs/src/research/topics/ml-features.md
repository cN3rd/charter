---
type: Design Topic
title: ML features
description: Model-driven audio and charting features, subprocess isolation for current beat trackers, and open questions on stems and difficulty estimation.
tags: [topic, stack, ml, open]
status: draft
---

# ML features

Which model-driven features belong in Charter, and how should models and weights be packaged and
licensed?

## Observed

- `ort` is a Rust interface to ONNX Runtime (MIT/Apache-2.0), succeeding the inactive
  `onnxruntime-rs`.
- Stem separation has a non-ML precedent in [Editor on Fire](../editors/editor-on-fire.md), which
  supports multi-stem playback with mute and solo using stems the user already supplies. Generating
  stems inside the editor is a separate, heavier problem.
- [ArrowVortex](../editors/arrowvortex.md) ships automatic difficulty estimation and an
  estimate-rating button in Chart Properties, giving heuristic or model-based difficulty rating
  direct precedent.

## Current Charter behavior

Charter currently uses neural models **only** for automatic timing, kept out of the workspace:

- `.github/check-layers.py` bans `burn` and `cubecl` crates from workspace dependencies so the
  core binary carries no in-process ML runtime (see [Architecture](../../architecture.md)).
- `charter-app` invokes optional external executables on explicit user consent (`beatthis-cli`
  for Beat This! and `timingator-cli` for Mapperatorinator). See
  [Automatic timing](../../autotiming.md), [Mapperatorinator](../../mapperatorinator.md),
  [Packaging](../../packaging.md) and [licensing](../constraints/licensing.md) for download
  verification, model sizes and weight-licence notes.
- Stem separation and difficulty estimation are not implemented.

## Open questions

- Whether stem separation (or multi-stem playback of user-supplied stems) belongs in Charter
- Whether difficulty estimation should use ruleset heuristics or an external model
- Whether any future ML feature uses the same optional external-subprocess pattern or an
  in-process runtime such as `ort`

## Evidence

Earlier research judged in-editor stem separation "research-grade for MVP" and post-1.0 work,
reasoning from model size, weights licensing, memory, inference cost and GPU-backend uncertainty
(**inferred**). The planned `ort` spike (30-second offline separation timing and memory check) was
never run.

Model-weight licences remain an independent check for every future model: a permissively licensed
runtime says nothing about the terms on the weights (see [licensing](../constraints/licensing.md)).
